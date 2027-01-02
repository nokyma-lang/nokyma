//! Runtime C11 minimalista con conteo de referencias **Perceus** (`Dup`/`Drop`/`Move` in-place)
//! y kernels matriciales 2D por bloques (`32x32`) con punteros `restrict` para auto-vectorización SIMD/FMA.

pub const C11_PERCEUS_RUNTIME: &str = r#"#define _POSIX_C_SOURCE 200809L
#include <stdint.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include <pthread.h>
#include <time.h>
#include <errno.h>
#include <limits.h>
#include <setjmp.h>
#include <stdatomic.h>

static void* nk_xmalloc(size_t n) {
    void* p = malloc(n > 0 ? n : 1);
    if (!p) { fprintf(stderr, "FATAL: Out of memory (malloc %zu bytes)\n", n); exit(3); }
    return p;
}
static void* nk_xcalloc(size_t count, size_t size) {
    void* p = calloc(count > 0 ? count : 1, size > 0 ? size : 1);
    if (!p) { fprintf(stderr, "FATAL: Out of memory (calloc %zu x %zu)\n", count, size); exit(3); }
    return p;
}
static void* nk_xrealloc(void* ptr, size_t n) {
    void* p = realloc(ptr, n > 0 ? n : 1);
    if (!p) { fprintf(stderr, "FATAL: Out of memory (realloc %zu bytes)\n", n); exit(3); }
    return p;
}

typedef enum {
    NK_UNIT = 0,
    NK_INT = 1,
    NK_FLOAT = 2,
    NK_BOOL = 3,
    NK_STR = 4,
    NK_LIST = 5,
    NK_STRUCT = 6,
    NK_ENUM = 7,
    NK_MAT = 8,
    NK_MAP = 9,
    NK_CHAN = 10,
    NK_CANCEL_TOKEN = 11,
    NK_CLOSURE = 12
} NkTag;

typedef struct NkVal NkVal;
typedef struct NkStr NkStr;
typedef struct NkList NkList;
typedef struct NkStruct NkStruct;
typedef struct NkEnum NkEnum;
typedef struct NkMat NkMat;
typedef struct NkMap NkMap;
typedef struct NkChan NkChan;
typedef struct NkClosure NkClosure;

typedef NkVal (*NkClosureFn)(const NkVal* captures, size_t n_caps, const NkVal* args, size_t n_args);

typedef struct NkCancelContext NkCancelContext;
typedef struct NkCancelWaiterReg NkCancelWaiterReg;

struct NkCancelContext {
    atomic_uint rc;
    atomic_bool cancelled;
    NkCancelContext* parent;
    pthread_mutex_t waiters_mu;
    NkCancelWaiterReg* waiters;
};

static void nk_cancel_context_retain(NkCancelContext* ctx);
static void nk_cancel_context_destroy(NkCancelContext* ctx);

struct NkCancelWaiterReg {
    NkCancelContext* context;
    NkChan* channel;
    NkCancelWaiterReg* context_next;
    NkCancelWaiterReg* local_next;
};

struct NkVal {
    uint8_t tag;
    union {
        int64_t i;
        double f;
        bool b;
        NkStr* s;
        NkList* list;
        NkStruct* st;
        NkEnum* en;
        NkMat* mat;
        NkMap* map;
        NkChan* ch;
        NkCancelContext* cancel;
        NkClosure* closure;
    } u;
};

struct NkClosure {
    uint32_t rc;
    NkClosureFn fn_ptr;
    size_t cap_count;
    NkVal* captures;
};

static inline NkVal nk_enum_new(
    const char* enum_name,
    const char* variant,
    size_t argc,
    const NkVal* args
);

struct NkStr {
    uint32_t rc;
    size_t len;
    char data[];
};

struct NkList {
    uint32_t rc;
    size_t len;
    size_t cap;
    NkVal* items;
};

typedef struct {
    const char* name;
    NkVal val;
} NkField;

struct NkStruct {
    uint32_t rc;
    const char* type_name;
    size_t field_count;
    NkField* fields;
};

struct NkEnum {
    uint32_t rc;
    const char* enum_name;
    const char* variant;
    size_t argc;
    NkVal* args;
    NkVal inline_arg;
};

struct NkMat {
    uint32_t rc;
    size_t rows;
    size_t cols;
    double* data;
};

/* Debug-only ownership probe used by AOT cleanup regression tests. */
static uint64_t nk_live_mats = 0;
static bool nk_track_live_mats = false;


#define NK_MAP_EMPTY 0x00u
#define NK_MAP_TOMB  0x01u
static inline uint8_t nk_map_h2(uint64_t h) {
    return (uint8_t)(0x80u | ((h >> 57) & 0x7Fu));
}

typedef struct {
    uint64_t hash;
    NkVal key;
    NkVal val;
} NkMapEntry;

struct NkMap {
    uint32_t rc;
    size_t len;
    size_t tombstones;
    size_t cap; /* power of 2 */
    uint8_t* ctrl;
    NkMapEntry* entries;
};

struct NkChan {
    uint32_t rc;
    pthread_mutex_t mu;
    pthread_cond_t not_empty;
    pthread_cond_t not_full;
    size_t max_cap;
    size_t len;
    size_t buf_cap;
    size_t head;
    size_t recv_waiters;
    size_t send_waiters;
    NkVal* buf;
};

static uint64_t nk_in_place_reuses = 0;

#define NK_IMMORTAL_RC 0xFFFFFFFFu
#ifdef NK_SINGLE_THREADED
#define NK_RC_INC(p) (++((p)->rc))
#define NK_RC_DEC_ZERO(p) (--((p)->rc) == 0)
#define NK_RC_IS_UNIQUE(p) ((p)->rc == 1)
#define NK_REUSE_INC() (++nk_in_place_reuses)
#else
#define NK_RC_INC(p) (__atomic_add_fetch(&((p)->rc), 1, __ATOMIC_RELAXED))
#define NK_RC_DEC_ZERO(p) (__atomic_sub_fetch(&((p)->rc), 1, __ATOMIC_ACQ_REL) == 0)
#define NK_RC_IS_UNIQUE(p) (__atomic_load_n(&((p)->rc), __ATOMIC_ACQUIRE) == 1)
#define NK_REUSE_INC() (__atomic_add_fetch(&nk_in_place_reuses, 1, __ATOMIC_RELAXED))
#endif

static inline NkVal nk_unit(void) {
    NkVal v; v.tag = NK_UNIT; v.u.i = 0; return v;
}
static inline NkVal nk_int(int64_t x) {
    NkVal v; v.tag = NK_INT; v.u.i = x; return v;
}
static inline NkVal nk_float(double x) {
    NkVal v; v.tag = NK_FLOAT; v.u.f = x; return v;
}
static inline NkVal nk_bool(bool x) {
    NkVal v; v.tag = NK_BOOL; v.u.b = x; return v;
}
static inline NkVal nk_str_immortal(NkStr* s) {
    NkVal v; v.tag = NK_STR; v.u.s = s; return v;
}

#define NK_SHORT_STR_CAP 31
#define NK_STR_POOL_MAX 64
static _Thread_local NkStr* nk_str_pool[NK_STR_POOL_MAX];
static _Thread_local size_t nk_str_pool_len = 0;

#define NK_ENUM_POOL_MAX 64
static _Thread_local NkEnum* nk_enum_pool[NK_ENUM_POOL_MAX];
static _Thread_local size_t nk_enum_pool_len = 0;

__attribute__((destructor))
static void nk_pools_cleanup(void) {
    while (nk_str_pool_len > 0) {
        free(nk_str_pool[--nk_str_pool_len]);
    }
    while (nk_enum_pool_len > 0) {
        free(nk_enum_pool[--nk_enum_pool_len]);
    }
}

static inline NkStr* nk_str_alloc_raw(size_t len) {
    if (len <= NK_SHORT_STR_CAP && nk_str_pool_len > 0) {
        NkStr* s = nk_str_pool[--nk_str_pool_len];
        s->rc = 1;
        s->len = len;
        return s;
    }
    size_t alloc_len = (len <= NK_SHORT_STR_CAP) ? NK_SHORT_STR_CAP : len;
    NkStr* s = (NkStr*)malloc(sizeof(NkStr) + alloc_len + 1);
    if (__builtin_expect(!s, 0)) { fprintf(stderr, "OOM NkStr\n"); exit(3); }
    s->rc = 1;
    s->len = len;
    return s;
}

static inline void nk_str_free_raw(NkStr* s) {
    if (s->len <= NK_SHORT_STR_CAP && nk_str_pool_len < NK_STR_POOL_MAX) {
        nk_str_pool[nk_str_pool_len++] = s;
        return;
    }
    free(s);
}

static inline NkEnum* nk_enum_alloc_raw(void) {
    if (nk_enum_pool_len > 0) {
        NkEnum* en = nk_enum_pool[--nk_enum_pool_len];
        en->rc = 1;
        return en;
    }
    NkEnum* en = (NkEnum*)malloc(sizeof(NkEnum));
    if (__builtin_expect(!en, 0)) { fprintf(stderr, "OOM NkEnum\n"); exit(3); }
    en->rc = 1;
    return en;
}

static inline void nk_enum_free_raw(NkEnum* en) {
    if (nk_enum_pool_len < NK_ENUM_POOL_MAX) {
        nk_enum_pool[nk_enum_pool_len++] = en;
        return;
    }
    free(en);
}

static inline NkVal nk_str_from_n(const char* raw, size_t len) {
    NkStr* s = nk_str_alloc_raw(len);
    if (len > 0) memcpy(s->data, raw, len);
    s->data[len] = '\0';
    NkVal v; v.tag = NK_STR; v.u.s = s;
    return v;
}

static inline size_t nk_fmt_i64_buf(int64_t val, char* end_ptr) {
    static const char digits[201] =
        "0001020304050607080910111213141516171819"
        "2021222324252627282930313233343536373839"
        "4041424344454647484950515253545556575859"
        "6061626364656667686970717273747576777879"
        "8081828384858687888990919293949596979899";
    char* p = end_ptr;
    bool neg = val < 0;
    uint64_t u = neg ? (0ULL - (uint64_t)val) : (uint64_t)val;
    while (u >= 100) {
        size_t idx = (size_t)((u % 100) * 2);
        u /= 100;
        *--p = digits[idx + 1];
        *--p = digits[idx];
    }
    if (u >= 10) {
        size_t idx = (size_t)(u * 2);
        *--p = digits[idx + 1];
        *--p = digits[idx];
    } else {
        *--p = (char)('0' + u);
    }
    if (neg) *--p = '-';
    return (size_t)(end_ptr - p);
}

static inline NkVal nk_str_from_i64(int64_t val) {
    char tmp[24];
    size_t len = nk_fmt_i64_buf(val, tmp + sizeof(tmp));
    return nk_str_from_n(tmp + sizeof(tmp) - len, len);
}

static inline NkVal nk_str_lit(const char* raw) {
    return nk_str_from_n(raw, strlen(raw));
}

static inline NkVal nk_retain(NkVal v) {
    if (__builtin_expect(v.tag <= NK_BOOL, 1)) return v;
    switch (v.tag) {
        case NK_STR:
            if (v.u.s->rc != NK_IMMORTAL_RC) NK_RC_INC(v.u.s);
            break;
        case NK_LIST: NK_RC_INC(v.u.list); break;
        case NK_STRUCT: NK_RC_INC(v.u.st); break;
        case NK_ENUM: NK_RC_INC(v.u.en); break;
        case NK_MAT: NK_RC_INC(v.u.mat); break;
        case NK_MAP: NK_RC_INC(v.u.map); break;
        case NK_CHAN: NK_RC_INC(v.u.ch); break;
        case NK_CANCEL_TOKEN: nk_cancel_context_retain(v.u.cancel); break;
        case NK_CLOSURE: NK_RC_INC(v.u.closure); break;
        default: break;
    }
    return v;
}

static void nk_release_slow(NkVal v);
static inline void nk_release(NkVal v) {
    if (__builtin_expect(v.tag <= NK_BOOL, 1)) return;
    nk_release_slow(v);
}

static void nk_release_slow(NkVal v) {
    switch (v.tag) {
        case NK_STR:
            if (v.u.s->rc != NK_IMMORTAL_RC && NK_RC_DEC_ZERO(v.u.s)) nk_str_free_raw(v.u.s);
            break;
        case NK_LIST:
            if (NK_RC_DEC_ZERO(v.u.list)) {
                for (size_t i = 0; i < v.u.list->len; i++) nk_release(v.u.list->items[i]);
                free(v.u.list->items);
                free(v.u.list);
            }
            break;
        case NK_STRUCT:
            if (NK_RC_DEC_ZERO(v.u.st)) {
                for (size_t i = 0; i < v.u.st->field_count; i++) nk_release(v.u.st->fields[i].val);
                free(v.u.st->fields);
                free(v.u.st);
            }
            break;
        case NK_ENUM:
            if (NK_RC_DEC_ZERO(v.u.en)) {
                if (v.u.en->argc == 1) {
                    nk_release(v.u.en->inline_arg);
                } else if (v.u.en->argc > 1) {
                    for (size_t i = 0; i < v.u.en->argc; i++) nk_release(v.u.en->args[i]);
                    free(v.u.en->args);
                }
                nk_enum_free_raw(v.u.en);
            }
            break;
        case NK_MAT:
            if (NK_RC_DEC_ZERO(v.u.mat)) {
                free(v.u.mat->data);
                free(v.u.mat);
                if (nk_track_live_mats) __atomic_sub_fetch(&nk_live_mats, 1, __ATOMIC_RELAXED);
            }
            break;
        case NK_MAP:
            if (NK_RC_DEC_ZERO(v.u.map)) {
                for (size_t i = 0; i < v.u.map->cap; i++) {
                    if (v.u.map->ctrl[i] >= 0x80u) {
                        nk_release(v.u.map->entries[i].key);
                        nk_release(v.u.map->entries[i].val);
                    }
                }
                free(v.u.map->ctrl);
                free(v.u.map->entries);
                free(v.u.map);
            }
            break;
        case NK_CANCEL_TOKEN:
            nk_cancel_context_destroy(v.u.cancel);
            break;
        case NK_CLOSURE:
            if (NK_RC_DEC_ZERO(v.u.closure)) {
                for (size_t i = 0; i < v.u.closure->cap_count; i++) {
                    nk_release(v.u.closure->captures[i]);
                }
                free(v.u.closure->captures);
                free(v.u.closure);
            }
            break;
        case NK_CHAN:
            if (NK_RC_DEC_ZERO(v.u.ch)) {
                NkChan* c = v.u.ch;
                for (size_t i = 0; i < c->len; i++) {
                    nk_release(c->buf[(c->head + i) % c->buf_cap]);
                }
                free(c->buf);
                pthread_cond_destroy(&c->not_empty);
                pthread_cond_destroy(&c->not_full);
                pthread_mutex_destroy(&c->mu);
                free(c);
            }
            break;
        default: break;
    }
}

static inline NkVal nk_closure_new(NkClosureFn fn_ptr, size_t cap_count, const NkVal* captures) {
    NkClosure* cl = (NkClosure*)nk_xmalloc(sizeof(NkClosure));
    cl->rc = 1;
    cl->fn_ptr = fn_ptr;
    cl->cap_count = cap_count;
    if (cap_count > 0) {
        cl->captures = (NkVal*)nk_xmalloc(sizeof(NkVal) * cap_count);
        for (size_t i = 0; i < cap_count; i++) {
            cl->captures[i] = captures[i];
        }
    } else {
        cl->captures = NULL;
    }
    NkVal v;
    v.tag = NK_CLOSURE;
    v.u.closure = cl;
    return v;
}

static inline NkVal nk_closure_call(NkVal callee, size_t argc, const NkVal* args) {
    if (callee.tag != NK_CLOSURE || callee.u.closure == NULL || callee.u.closure->fn_ptr == NULL) {
        fprintf(stderr, "FATAL: Attempted indirect call on non-closure value (tag=%d)\n", (int)callee.tag);
        exit(2);
    }
    NkClosure* cl = callee.u.closure;
    NkVal res = cl->fn_ptr(cl->captures, cl->cap_count, args, argc);
    for (size_t i = 0; i < argc; i++) {
        nk_release(args[i]);
    }
    nk_release(callee);
    return res;
}

typedef struct NkCleanupSlot {
    NkVal* value;
    struct NkCleanupSlot* next;
} NkCleanupSlot;

typedef struct NkCleanupFrame {
    NkCleanupSlot* slots;
    struct NkCleanupFrame* prev;
} NkCleanupFrame;

static _Thread_local NkCleanupFrame* nk_active_cleanup_frame = NULL;

static void nk_cleanup_frame_push(NkCleanupFrame* frame) {
    frame->slots = NULL;
    frame->prev = nk_active_cleanup_frame;
    nk_active_cleanup_frame = frame;
}

static void nk_cleanup_track(NkCleanupSlot* slot, NkVal* value) {
    slot->value = value;
    slot->next = nk_active_cleanup_frame ? nk_active_cleanup_frame->slots : NULL;
    if (nk_active_cleanup_frame != NULL) nk_active_cleanup_frame->slots = slot;
}

/* Move an owned temporary out of its cleanup slot before transferring it. */
static inline NkVal nk_cleanup_take(NkCleanupSlot* slot) {
    if (slot == NULL || slot->value == NULL) return nk_unit();
    NkVal out = *slot->value;
    *slot->value = nk_unit();
    return out;
}

/* Release an owned temporary and clear its slot atomically from the emitter's perspective. */
static inline void nk_cleanup_release(NkCleanupSlot* slot) {
    nk_release(nk_cleanup_take(slot));
}

/* Normal function exit: release every tracked value except the returned value. */
static void nk_cleanup_frame_release_except(NkCleanupFrame* frame, NkVal* except) {
    for (NkCleanupSlot* slot = frame->slots; slot != NULL; slot = slot->next) {
        if (slot->value != NULL && slot->value != except) {
            NkVal owned = *slot->value;
            *slot->value = nk_unit();
            nk_release(owned);
        }
    }
}

static void nk_cleanup_frame_pop(void) {
    if (nk_active_cleanup_frame == NULL) return;
    NkCleanupFrame* frame = nk_active_cleanup_frame;
    nk_active_cleanup_frame = frame->prev;
    frame->slots = NULL;
    frame->prev = NULL;
}

/* Called before longjmp/exit while every registered C stack frame is still alive. */
static void nk_cleanup_unwind_all(void) {
    while (nk_active_cleanup_frame != NULL) {
        NkCleanupFrame* frame = nk_active_cleanup_frame;
        nk_active_cleanup_frame = frame->prev;
        for (NkCleanupSlot* slot = frame->slots; slot != NULL; slot = slot->next) {
            if (slot->value != NULL) {
                NkVal owned = *slot->value;
                *slot->value = nk_unit();
                nk_release(owned);
            }
        }
        frame->slots = NULL;
        frame->prev = NULL;
    }
}

static NkVal nk_chan_create(size_t max_cap) {
    NkChan* c = (NkChan*)malloc(sizeof(NkChan));
    if (!c) { fprintf(stderr, "OOM NkChan\n"); exit(3); }
    c->rc = 1;
    pthread_mutex_init(&c->mu, NULL);
    pthread_cond_init(&c->not_empty, NULL);
    pthread_cond_init(&c->not_full, NULL);
    c->max_cap = max_cap;
    c->len = 0;
    c->head = 0;
    c->recv_waiters = 0;
    c->send_waiters = 0;
    c->buf_cap = max_cap > 0 ? max_cap : 16;
    c->buf = (NkVal*)malloc(sizeof(NkVal) * c->buf_cap);
    if (!c->buf) { fprintf(stderr, "OOM NkChan buf\n"); exit(3); }
    NkVal v; v.tag = NK_CHAN; v.u.ch = c;
    return v;
}

static NkVal nk_std_channel(void) {
    return nk_chan_create(0);
}

static NkVal nk_std_channel_bounded(NkVal cap) {
    size_t c = cap.u.i > 0 ? (size_t)cap.u.i : 1;
    return nk_chan_create(c);
}

/* Internal AOT test probe: number of threads currently blocked on this channel. */
static NkVal nk_std_channel_waiter_count(NkVal ch) {
    NkChan* channel = ch.u.ch;
    pthread_mutex_lock(&channel->mu);
    size_t count = channel->send_waiters + channel->recv_waiters;
    pthread_mutex_unlock(&channel->mu);
    nk_release(ch);
    return nk_int((int64_t)count);
}

static NkVal nk_std_send(NkVal ch, NkVal msg) {
    NkChan* c = ch.u.ch;
    pthread_mutex_lock(&c->mu);
    if (c->max_cap > 0) {
        while (c->len >= c->max_cap) {
            c->send_waiters++;
            pthread_cond_wait(&c->not_full, &c->mu);
            c->send_waiters--;
        }
    } else if (c->len == c->buf_cap) {
        size_t new_cap = c->buf_cap * 2;
        NkVal* nb = (NkVal*)malloc(sizeof(NkVal) * new_cap);
        if (!nb) { fprintf(stderr, "OOM NkChan grow\n"); exit(3); }
        for (size_t i = 0; i < c->len; i++) {
            nb[i] = c->buf[(c->head + i) % c->buf_cap];
        }
        free(c->buf);
        c->buf = nb;
        c->head = 0;
        c->buf_cap = new_cap;
    }
    size_t tail = c->head + c->len;
    if (tail >= c->buf_cap) tail -= c->buf_cap;
    c->buf[tail] = msg;
    c->len++;
    if (c->recv_waiters > 0) pthread_cond_signal(&c->not_empty);
    pthread_mutex_unlock(&c->mu);
    nk_release(ch);
    return nk_unit();
}

static NkVal nk_std_recv(NkVal ch) {
    NkChan* c = ch.u.ch;
    pthread_mutex_lock(&c->mu);
    while (c->len == 0) {
        c->recv_waiters++;
        pthread_cond_wait(&c->not_empty, &c->mu);
        c->recv_waiters--;
    }
    NkVal out = c->buf[c->head];
    size_t next_head = c->head + 1;
    c->head = (next_head == c->buf_cap) ? 0 : next_head;
    c->len--;
    if (c->send_waiters > 0) pthread_cond_signal(&c->not_full);
    pthread_mutex_unlock(&c->mu);
    nk_release(ch);
    return out;
}

static NkVal nk_std_recv_timeout_or(NkVal ch, NkVal ms, NkVal def) {
    NkChan* c = ch.u.ch;
    pthread_mutex_lock(&c->mu);
    if (c->len == 0) {
        struct timespec ts;
        clock_gettime(CLOCK_REALTIME, &ts);
        int64_t wait_ms = ms.u.i > 0 ? ms.u.i : 0;
        ts.tv_sec += wait_ms / 1000;
        ts.tv_nsec += (wait_ms % 1000) * 1000000L;
        if (ts.tv_nsec >= 1000000000L) {
            ts.tv_sec += 1;
            ts.tv_nsec -= 1000000000L;
        }
        while (c->len == 0) {
            int rc = pthread_cond_timedwait(&c->not_empty, &c->mu, &ts);
            if (rc == ETIMEDOUT) break;
        }
    }
    if (c->len > 0) {
        NkVal out = c->buf[c->head];
        c->head = (c->head + 1) % c->buf_cap;
        c->len--;
        pthread_cond_signal(&c->not_full);
        pthread_mutex_unlock(&c->mu);
        nk_release(ch);
        nk_release(def);
        return out;
    }
    pthread_mutex_unlock(&c->mu);
    nk_release(ch);
    return def;
}

static NkVal nk_std_sleep_ms(NkVal ms) {
    if (ms.u.i > 0) {
        struct timespec ts;
        ts.tv_sec = ms.u.i / 1000;
        ts.tv_nsec = (ms.u.i % 1000) * 1000000L;
        nanosleep(&ts, NULL);
    }
    return nk_unit();
}

typedef struct NkSyncScope {
    pthread_t* threads;
    size_t len;
    size_t cap;
    struct NkSyncScope* prev;
} NkSyncScope;

static _Thread_local NkSyncScope* nk_active_sync_scope = NULL;

static void nk_sync_scope_push(NkSyncScope* sc) {
    sc->prev = nk_active_sync_scope;
    nk_active_sync_scope = sc;
}

static void nk_sync_scope_pop(NkSyncScope* sc) {
    NkSyncScope** cursor = &nk_active_sync_scope;
    while (*cursor != NULL && *cursor != sc) cursor = &(*cursor)->prev;
    if (*cursor == sc) *cursor = sc->prev;
    sc->prev = NULL;
}

static void nk_sync_push(NkSyncScope* sc, pthread_t t) {
    if (sc->len == sc->cap) {
        size_t nc = sc->cap ? sc->cap * 2 : 8;
        sc->threads = (pthread_t*)realloc(sc->threads, sizeof(pthread_t) * nc);
        if (!sc->threads) { fprintf(stderr, "OOM NkSyncScope\n"); exit(3); }
        sc->cap = nc;
    }
    sc->threads[sc->len++] = t;
}

static _Thread_local jmp_buf nk_task_jmp;
static _Thread_local bool nk_task_jmp_active = false;
static _Thread_local const char* nk_task_err = NULL;
static _Thread_local char nk_task_err_buf[1024];
static _Thread_local bool nk_task_was_cancelled = false;
static _Thread_local NkCancelContext* nk_current_cancel_context = NULL;

static bool nk_cancel_context_is_cancelled_from(NkCancelContext* base) {
    for (NkCancelContext* ctx = base; ctx != NULL; ctx = ctx->parent) {
        if (atomic_load_explicit(&ctx->cancelled, memory_order_acquire)) return true;
    }
    return false;
}

static bool nk_cancel_context_is_cancelled(void) {
    return nk_cancel_context_is_cancelled_from(nk_current_cancel_context);
}

static void nk_cancel_context_init(NkCancelContext* ctx, NkCancelContext* parent) {
    atomic_init(&ctx->rc, 1);
    atomic_init(&ctx->cancelled, false);
    ctx->parent = parent;
    if (parent != NULL) nk_cancel_context_retain(parent);
    ctx->waiters = NULL;
    if (pthread_mutex_init(&ctx->waiters_mu, NULL) != 0) {
        fprintf(stderr, "Failed to initialize cancellation waiter mutex");
        exit(3);
    }
}

static void nk_cancel_context_retain(NkCancelContext* ctx) {
    if (ctx != NULL) atomic_fetch_add_explicit(&ctx->rc, 1, memory_order_relaxed);
}

static void nk_cancel_context_destroy(NkCancelContext* ctx) {
    NkCancelContext* current = ctx;
    while (current != NULL) {
        if (atomic_fetch_sub_explicit(&current->rc, 1, memory_order_acq_rel) != 1) return;
        pthread_mutex_lock(&current->waiters_mu);
        bool has_waiters = current->waiters != NULL;
        pthread_mutex_unlock(&current->waiters_mu);
        if (has_waiters) {
            fprintf(stderr, "Cancellation context destroyed with active channel waiters");
            fputc(10, stderr);
        }
        NkCancelContext* parent = current->parent;
        pthread_mutex_destroy(&current->waiters_mu);
        free(current);
        current = parent;
    }
}

static void nk_cancel_wake_waiters(NkCancelContext* ctx) {
    pthread_mutex_lock(&ctx->waiters_mu);
    size_t count = 0;
    for (NkCancelWaiterReg* reg = ctx->waiters; reg != NULL; reg = reg->context_next) {
        count++;
    }
    NkChan** channels = count == 0 ? NULL : (NkChan**)malloc(sizeof(NkChan*) * count);
    if (count > 0 && channels == NULL) {
        pthread_mutex_unlock(&ctx->waiters_mu);
        fprintf(stderr, "OOM snapshotting cancellation waiters\n");
        exit(3);
    }
    size_t index = 0;
    for (NkCancelWaiterReg* reg = ctx->waiters; reg != NULL; reg = reg->context_next) {
        NkVal channel_value;
        channel_value.tag = NK_CHAN;
        channel_value.u.ch = reg->channel;
        nk_retain(channel_value);
        channels[index++] = reg->channel;
    }
    // Cancellation is monotonic; unregister still owns each local registration
    // and will free it even though the context no longer retains the list.
    ctx->waiters = NULL;
    pthread_mutex_unlock(&ctx->waiters_mu);

    for (size_t i = 0; i < count; i++) {
        NkChan* channel = channels[i];
        pthread_mutex_lock(&channel->mu);
        pthread_cond_broadcast(&channel->not_empty);
        pthread_cond_broadcast(&channel->not_full);
        pthread_mutex_unlock(&channel->mu);
        NkVal channel_value;
        channel_value.tag = NK_CHAN;
        channel_value.u.ch = channel;
        nk_release(channel_value);
    }
    free(channels);
}

static NkCancelWaiterReg* nk_cancel_register_channel_waiter(NkChan* channel, NkCancelContext* base_context) {
    NkCancelWaiterReg* local_head = NULL;
    for (NkCancelContext* ctx = base_context; ctx != NULL; ctx = ctx->parent) {
        NkCancelWaiterReg* reg = (NkCancelWaiterReg*)malloc(sizeof(NkCancelWaiterReg));
        if (reg == NULL) {
            fprintf(stderr, "OOM registering cancellation waiter\n");
            exit(3);
        }
        reg->context = ctx;
        reg->channel = channel;
        pthread_mutex_lock(&ctx->waiters_mu);
        if (atomic_load_explicit(&ctx->cancelled, memory_order_acquire)) {
            pthread_mutex_unlock(&ctx->waiters_mu);
            free(reg);
            break;
        }
        reg->context_next = ctx->waiters;
        ctx->waiters = reg;
        pthread_mutex_unlock(&ctx->waiters_mu);
        reg->local_next = local_head;
        local_head = reg;
    }
    return local_head;
}

static void nk_cancel_unregister_channel_waiter(NkCancelWaiterReg* local_head) {
    while (local_head != NULL) {
        NkCancelWaiterReg* reg = local_head;
        local_head = reg->local_next;
        NkCancelContext* ctx = reg->context;
        pthread_mutex_lock(&ctx->waiters_mu);
        NkCancelWaiterReg** cursor = &ctx->waiters;
        while (*cursor != NULL && *cursor != reg) {
            cursor = &(*cursor)->context_next;
        }
        if (*cursor == reg) {
            *cursor = reg->context_next;
        }
        pthread_mutex_unlock(&ctx->waiters_mu);
        free(reg);
    }
}

static void nk_cancel_context_cancel(NkCancelContext* context) {
    if (context != NULL) {
        atomic_store_explicit(&context->cancelled, true, memory_order_release);
        nk_cancel_wake_waiters(context);
    }
}

static void nk_cancel_context_cancel_current(void) {
    nk_cancel_context_cancel(nk_current_cancel_context);
}

static void nk_trap_rt(const char* msg);
static NkVal nk_cancelable_channel_error(NkVal ch, NkVal token, const char* message);

static NkVal nk_cancelable_channel_error(NkVal ch, NkVal token, const char* message) {
    nk_release(ch);
    nk_release(token);
    NkVal error = nk_str_lit(message);
    NkVal result_args[1] = { error };
    return nk_enum_new("Result", "Err", 1, result_args);
}

static NkVal nk_std_current_cancel_token(void) {
    if (nk_current_cancel_context == NULL) nk_trap_rt("current_cancel_token requires an active task context");
    nk_cancel_context_retain(nk_current_cancel_context);
    NkVal token;
    token.tag = NK_CANCEL_TOKEN;
    token.u.cancel = nk_current_cancel_context;
    return token;
}

static NkVal nk_std_is_cancelled(NkVal token) {
    if (token.tag != NK_CANCEL_TOKEN || token.u.cancel == NULL) {
        nk_release(token);
        nk_trap_rt("is_cancelled expects CancellationToken");
    }
    bool cancelled = nk_cancel_context_is_cancelled_from(token.u.cancel);
    nk_release(token);
    return nk_bool(cancelled);
}

static NkVal nk_std_cancel_token(NkVal token) {
    if (token.tag != NK_CANCEL_TOKEN || token.u.cancel == NULL) {
        nk_release(token);
        nk_trap_rt("cancel_token expects CancellationToken");
    }
    nk_cancel_context_cancel(token.u.cancel);
    nk_release(token);
    return nk_unit();
}

static NkVal nk_std_send_cancelable(NkVal ch, NkVal msg, NkVal token) {
    if (token.tag != NK_CANCEL_TOKEN || token.u.cancel == NULL) {
        nk_release(ch);
        nk_release(msg);
        nk_release(token);
        nk_trap_rt("send_cancelable expects CancellationToken");
    }
    NkChan* channel = ch.u.ch;
    NkCancelContext* cancel_context = token.u.cancel;
    NkCancelWaiterReg* registrations = nk_cancel_register_channel_waiter(channel, cancel_context);
    pthread_mutex_lock(&channel->mu);
    while (channel->max_cap > 0 && channel->len >= channel->max_cap &&
           !nk_cancel_context_is_cancelled_from(cancel_context)) {
        channel->send_waiters++;
        int wait_status = pthread_cond_wait(&channel->not_full, &channel->mu);
        channel->send_waiters--;
        if (wait_status != 0) {
            pthread_mutex_unlock(&channel->mu);
            nk_cancel_unregister_channel_waiter(registrations);
            nk_release(msg);
            return nk_cancelable_channel_error(ch, token, "send_cancelable condition wait failed");
        }
    }
    if (nk_cancel_context_is_cancelled_from(cancel_context)) {
        pthread_mutex_unlock(&channel->mu);
        nk_cancel_unregister_channel_waiter(registrations);
        nk_release(ch);
        nk_release(msg);
        nk_release(token);
        NkVal cancelled = nk_enum_new("ChannelSendOutcome", "Cancelled", 0, NULL);
        NkVal result_args[1] = { cancelled };
        return nk_enum_new("Result", "Ok", 1, result_args);
    }

    if (channel->max_cap == 0 && channel->len == channel->buf_cap) {
        size_t new_cap = channel->buf_cap * 2;
        NkVal* next = (NkVal*)malloc(sizeof(NkVal) * new_cap);
        if (next == NULL) {
            pthread_mutex_unlock(&channel->mu);
            nk_cancel_unregister_channel_waiter(registrations);
            nk_release(msg);
            return nk_cancelable_channel_error(ch, token, "Out of memory growing channel");
        }
        for (size_t i = 0; i < channel->len; i++) {
            next[i] = channel->buf[(channel->head + i) % channel->buf_cap];
        }
        free(channel->buf);
        channel->buf = next;
        channel->head = 0;
        channel->buf_cap = new_cap;
    }
    size_t tail = (channel->head + channel->len) % channel->buf_cap;
    channel->buf[tail] = msg;
    channel->len++;
    if (channel->recv_waiters > 0) pthread_cond_signal(&channel->not_empty);
    pthread_mutex_unlock(&channel->mu);
    nk_cancel_unregister_channel_waiter(registrations);
    nk_release(ch);
    nk_release(token);

    NkVal sent = nk_enum_new("ChannelSendOutcome", "Sent", 0, NULL);
    NkVal result_args[1] = { sent };
    return nk_enum_new("Result", "Ok", 1, result_args);
}

static NkVal nk_std_recv_cancelable(NkVal ch, NkVal token) {
    if (token.tag != NK_CANCEL_TOKEN || token.u.cancel == NULL) {
        nk_release(ch);
        nk_release(token);
        nk_trap_rt("recv_cancelable expects CancellationToken");
    }
    NkChan* channel = ch.u.ch;
    NkCancelContext* cancel_context = token.u.cancel;
    NkCancelWaiterReg* registrations = nk_cancel_register_channel_waiter(channel, cancel_context);
    pthread_mutex_lock(&channel->mu);
    while (channel->len == 0 && !nk_cancel_context_is_cancelled_from(cancel_context)) {
        channel->recv_waiters++;
        int wait_status = pthread_cond_wait(&channel->not_empty, &channel->mu);
        channel->recv_waiters--;
        if (wait_status != 0) {
            pthread_mutex_unlock(&channel->mu);
            nk_cancel_unregister_channel_waiter(registrations);
            return nk_cancelable_channel_error(ch, token, "recv_cancelable condition wait failed");
        }
    }
    if (nk_cancel_context_is_cancelled_from(cancel_context)) {
        pthread_mutex_unlock(&channel->mu);
        nk_cancel_unregister_channel_waiter(registrations);
        nk_release(ch);
        nk_release(token);
        NkVal cancelled = nk_enum_new("ChannelRecvOutcome", "Cancelled", 0, NULL);
        NkVal result_args[1] = { cancelled };
        return nk_enum_new("Result", "Ok", 1, result_args);
    }

    NkVal value = channel->buf[channel->head];
    channel->head = (channel->head + 1) % channel->buf_cap;
    channel->len--;
    if (channel->send_waiters > 0) pthread_cond_signal(&channel->not_full);
    pthread_mutex_unlock(&channel->mu);
    nk_cancel_unregister_channel_waiter(registrations);
    nk_release(ch);
    nk_release(token);
    NkVal received_args[1] = { value };
    NkVal received = nk_enum_new("ChannelRecvOutcome", "Received", 1, received_args);
    NkVal result_args[1] = { received };
    return nk_enum_new("Result", "Ok", 1, result_args);
}

static NkVal nk_std_recv_timeout_cancelable(NkVal ch, NkVal ms, NkVal token) {
    if (token.tag != NK_CANCEL_TOKEN || token.u.cancel == NULL) {
        nk_release(ch);
        nk_release(ms);
        nk_release(token);
        nk_trap_rt("recv_timeout_cancelable expects CancellationToken");
    }
    if (ms.u.i < 0) {
        nk_release(ms);
        return nk_cancelable_channel_error(ch, token, "recv_timeout_cancelable timeout must be non-negative");
    }

    struct timespec deadline;
    if (clock_gettime(CLOCK_REALTIME, &deadline) != 0) {
        nk_release(ms);
        return nk_cancelable_channel_error(ch, token, "recv_timeout_cancelable could not read clock");
    }

    int64_t wait_ms = ms.u.i;
    nk_release(ms);
    int64_t deadline_sec = (int64_t)deadline.tv_sec + wait_ms / 1000;
    long deadline_nsec = deadline.tv_nsec + (long)(wait_ms % 1000) * 1000000L;
    if (deadline_nsec >= 1000000000L) {
        deadline_sec++;
        deadline_nsec -= 1000000000L;
    }
    if ((time_t)deadline_sec != deadline_sec) {
        return nk_cancelable_channel_error(ch, token, "recv_timeout_cancelable deadline is out of range");
    }
    deadline.tv_sec = (time_t)deadline_sec;
    deadline.tv_nsec = deadline_nsec;

    NkChan* channel = ch.u.ch;
    NkCancelContext* cancel_context = token.u.cancel;
    NkCancelWaiterReg* registrations = nk_cancel_register_channel_waiter(channel, cancel_context);
    pthread_mutex_lock(&channel->mu);

    int wait_status = 0;
    while (channel->len == 0 && !nk_cancel_context_is_cancelled_from(cancel_context) && wait_status != ETIMEDOUT) {
        channel->recv_waiters++;
        wait_status = pthread_cond_timedwait(&channel->not_empty, &channel->mu, &deadline);
        channel->recv_waiters--;
        if (wait_status != 0 && wait_status != ETIMEDOUT) {
            pthread_mutex_unlock(&channel->mu);
            nk_cancel_unregister_channel_waiter(registrations);
            return nk_cancelable_channel_error(ch, token, "recv_timeout_cancelable condition wait failed");
        }
    }

    if (nk_cancel_context_is_cancelled_from(cancel_context)) {
        pthread_mutex_unlock(&channel->mu);
        nk_cancel_unregister_channel_waiter(registrations);
        nk_release(ch);
        nk_release(token);
        NkVal cancelled = nk_enum_new("ChannelRecvOutcome", "Cancelled", 0, NULL);
        NkVal result_args[1] = { cancelled };
        return nk_enum_new("Result", "Ok", 1, result_args);
    }
    if (channel->len == 0) {
        pthread_mutex_unlock(&channel->mu);
        nk_cancel_unregister_channel_waiter(registrations);
        nk_release(ch);
        nk_release(token);
        NkVal timed_out = nk_enum_new("ChannelRecvOutcome", "TimedOut", 0, NULL);
        NkVal result_args[1] = { timed_out };
        return nk_enum_new("Result", "Ok", 1, result_args);
    }

    NkVal value = channel->buf[channel->head];
    channel->head = (channel->head + 1) % channel->buf_cap;
    channel->len--;
    if (channel->send_waiters > 0) pthread_cond_signal(&channel->not_full);
    pthread_mutex_unlock(&channel->mu);
    nk_cancel_unregister_channel_waiter(registrations);
    nk_release(ch);
    nk_release(token);
    NkVal received_args[1] = { value };
    NkVal received = nk_enum_new("ChannelRecvOutcome", "Received", 1, received_args);
    NkVal result_args[1] = { received };
    return nk_enum_new("Result", "Ok", 1, result_args);
}

static char* nk_task_error_copy(const char* err) {
    if (err == NULL) return NULL;
    size_t len = strlen(err) + 1;
    char* copy = (char*)malloc(len);
    if (copy == NULL) {
        fprintf(stderr, "OOM copying task error\n");
        exit(3);
    }
    memcpy(copy, err, len);
    return copy;
}

typedef enum {
    NK_TASK_COMPLETED = 0,
    NK_TASK_FAILED = 1,
    NK_TASK_CANCELLED = 2
} NkTaskStatus;

typedef struct {
    NkTaskStatus status;
    char* error;
} NkTaskResult;

static NkTaskResult* nk_task_result_new(NkTaskStatus status, char* error) {
    NkTaskResult* result = (NkTaskResult*)malloc(sizeof(NkTaskResult));
    if (result == NULL) {
        fprintf(stderr, "OOM allocating task result\n");
        exit(3);
    }
    result->status = status;
    result->error = error;
    return result;
}

/* Joins all tasks in spawn order and preserves the first failure in that order. */
static char* nk_sync_join_collect(NkSyncScope* sc) {
    char* first_err = NULL;
    for (size_t i = 0; i < sc->len; i++) {
        void* ret = NULL;
        pthread_join(sc->threads[i], &ret);
        NkTaskResult* task_result = (NkTaskResult*)ret;
        if (task_result == NULL) continue;
        if (task_result->status == NK_TASK_FAILED && task_result->error != NULL && first_err == NULL) {
            first_err = task_result->error;
            task_result->error = NULL;
        }
        free(task_result->error);
        free(task_result);
    }
    free(sc->threads);
    sc->threads = NULL;
    sc->len = 0;
    sc->cap = 0;
    return first_err;
}

/* Join all scopes owned by this thread without replacing its active failure. */
static char* nk_sync_abort_active_collect(void) {
    /* A failing/cancelled task cancels its own subtree before joining descendants. */
    nk_cancel_context_cancel_current();
    char* first_err = NULL;
    while (nk_active_sync_scope != NULL) {
        NkSyncScope* sc = nk_active_sync_scope;
        nk_active_sync_scope = sc->prev;
        sc->prev = NULL;
        char* child_err = nk_sync_join_collect(sc);
        if (child_err != NULL && first_err == NULL) first_err = child_err;
        else free(child_err);
    }
    nk_cleanup_unwind_all();
    return first_err;
}

static void nk_sync_abort_active(void) {
    free(nk_sync_abort_active_collect());
}

static void nk_cancel_checkpoint(void) {
    if (!nk_cancel_context_is_cancelled()) return;
    char* descendant_err = nk_sync_abort_active_collect();
    if (descendant_err != NULL) {
        snprintf(nk_task_err_buf, sizeof(nk_task_err_buf), "%s", descendant_err);
        free(descendant_err);
        nk_task_err = nk_task_err_buf;
        nk_task_was_cancelled = false;
        if (nk_task_jmp_active) longjmp(nk_task_jmp, 2);
        fprintf(stderr, "Error de tarea AOT durante cancelación: %s\n", nk_task_err);
        exit(2);
    }
    nk_task_was_cancelled = true;
    if (nk_task_jmp_active) longjmp(nk_task_jmp, 4);
    fprintf(stderr, "Ejecución AOT cancelada fuera de un contexto de tarea\n");
    exit(4);
}

static void nk_sync_join_all(NkSyncScope* sc) {
    nk_sync_scope_pop(sc);
    char* first_err = nk_sync_join_collect(sc);
    if (first_err != NULL) {
        if (nk_task_jmp_active) {
            snprintf(nk_task_err_buf, sizeof(nk_task_err_buf), "%s", first_err);
            free(first_err);
            nk_sync_abort_active();
            nk_task_err = nk_task_err_buf;
            longjmp(nk_task_jmp, 2);
        }
        fprintf(stderr, "Error propagado desde tarea AOT en sync: %s\n", first_err);
        free(first_err);
        nk_sync_abort_active();
        exit(2);
    }
}

static inline NkVal nk_move(NkVal* slot) {
    NkVal out = *slot;
    slot->tag = NK_UNIT;
    slot->u.i = 0;
    return out;
}

static inline void nk_assign(NkVal* slot, NkVal rhs) {
    nk_release(*slot);
    *slot = rhs;
}

#define NK_TRACE_MAX 128
static _Thread_local const char* nk_trace_frames[NK_TRACE_MAX];
static _Thread_local size_t nk_trace_depth = 0;

static inline void nk_trace_push(const char* fn_name) {
    if (nk_trace_depth < NK_TRACE_MAX) {
        nk_trace_frames[nk_trace_depth] = fn_name;
    }
    nk_trace_depth++;
}

static inline void nk_trace_pop(void) {
    if (nk_trace_depth > 0) nk_trace_depth--;
}

static void nk_trace_dump(void) {
    if (nk_trace_depth == 0) return;
    fprintf(stderr, "Stack trace:\n");
    size_t top = nk_trace_depth < NK_TRACE_MAX ? nk_trace_depth : NK_TRACE_MAX;
    for (size_t i = top; i > 0; i--) {
        fprintf(stderr, "  at %s()\n", nk_trace_frames[i - 1]);
    }
}

static inline void nk_assert(bool cond, const char* msg) {
    if (!cond) {
        fprintf(stderr, "Violación de contrato AOT: %s\n", msg);
        nk_trace_dump();
        snprintf(nk_task_err_buf, sizeof(nk_task_err_buf), "%s", msg);
        nk_sync_abort_active();
        if (nk_task_jmp_active) {
            nk_task_err = nk_task_err_buf;
            longjmp(nk_task_jmp, 2);
        }
        exit(2);
    }
}

static bool nk_val_eq(NkVal a, NkVal b) {
    if (a.tag != b.tag) return false;
    switch (a.tag) {
        case NK_UNIT: return true;
        case NK_INT: return a.u.i == b.u.i;
        case NK_FLOAT: return a.u.f == b.u.f;
        case NK_BOOL: return a.u.b == b.u.b;
        case NK_STR:
            return a.u.s->len == b.u.s->len && memcmp(a.u.s->data, b.u.s->data, a.u.s->len) == 0;
        default: return false;
    }
}

__attribute__((cold, noreturn))
static void nk_trap_rt(const char* msg) {
    fprintf(stderr, "🚨 PANIC AOT C11: %s\n", msg);
    snprintf(nk_task_err_buf, sizeof(nk_task_err_buf), "%s", msg);
    nk_sync_abort_active();
    if (nk_task_jmp_active) {
        nk_task_err = nk_task_err_buf;
        longjmp(nk_task_jmp, 3);
    }
    exit(3);
}

static inline int64_t nk_i64_add(int64_t a, int64_t b) {
    int64_t r;
    if (__builtin_expect(__builtin_add_overflow(a, b, &r), 0)) nk_trap_rt("Desbordamiento de entero (Int overflow) en '+'");
    return r;
}
static inline int64_t nk_i64_sub(int64_t a, int64_t b) {
    int64_t r;
    if (__builtin_expect(__builtin_sub_overflow(a, b, &r), 0)) nk_trap_rt("Desbordamiento de entero (Int overflow) en '-'");
    return r;
}
static inline int64_t nk_i64_mul(int64_t a, int64_t b) {
    int64_t r;
    if (__builtin_expect(__builtin_mul_overflow(a, b, &r), 0)) nk_trap_rt("Desbordamiento de entero (Int overflow) en '*'");
    return r;
}
static inline int64_t nk_i64_div(int64_t a, int64_t b) {
    if (__builtin_expect(b == 0, 0)) nk_trap_rt("Division by zero");
    if (__builtin_expect(a == INT64_MIN && b == -1, 0)) nk_trap_rt("Desbordamiento de entero (INT64_MIN / -1)");
    return a / b;
}
static inline int64_t nk_i64_mod(int64_t a, int64_t b) {
    if (__builtin_expect(b == 0, 0)) nk_trap_rt("Módulo por cero");
    if (__builtin_expect(a == INT64_MIN && b == -1, 0)) return 0;
    return a % b;
}
static inline double nk_f64_add(double a, double b) { return a + b; }
static inline double nk_f64_sub(double a, double b) { return a - b; }
static inline double nk_f64_mul(double a, double b) { return a * b; }
static inline double nk_f64_div(double a, double b) { return a / b; }

static NkVal nk_std_map_get_checked(NkVal mv, NkVal key, bool* found_out);
static NkVal nk_std_to_string(NkVal v);

static inline NkVal nk_add(NkVal a, NkVal b) {
    if (__builtin_expect(a.tag == NK_INT && b.tag == NK_INT, 1)) {
        int64_t r;
        if (__builtin_expect(__builtin_add_overflow(a.u.i, b.u.i, &r), 0)) nk_trap_rt("Desbordamiento de entero (Int overflow) en '+'");
        return nk_int(r);
    }
    if (a.tag == NK_FLOAT && b.tag == NK_FLOAT) return nk_float(a.u.f + b.u.f);
    if (a.tag == NK_STR && b.tag == NK_STR) {
        size_t len = a.u.s->len + b.u.s->len;
        NkStr* s = nk_str_alloc_raw(len);
        memcpy(s->data, a.u.s->data, a.u.s->len);
        memcpy(s->data + a.u.s->len, b.u.s->data, b.u.s->len);
        s->data[len] = '\0';
        nk_release(a); nk_release(b);
        NkVal v; v.tag = NK_STR; v.u.s = s;
        return v;
    }
    nk_release(a);
    nk_release(b);
    nk_trap_rt("Error de tipos en nk_add");
    return nk_unit();
}

static inline NkVal nk_str_concat_lit_val(const char* pfx, size_t pfx_len, NkVal b) {
    if (__builtin_expect(b.tag == NK_INT, 1)) {
        char tmp[24];
        size_t nlen = nk_fmt_i64_buf(b.u.i, tmp + sizeof(tmp));
        size_t total = pfx_len + nlen;
        NkStr* s = nk_str_alloc_raw(total);
        if (pfx_len > 0) memcpy(s->data, pfx, pfx_len);
        memcpy(s->data + pfx_len, tmp + sizeof(tmp) - nlen, nlen);
        s->data[total] = '\0';
        NkVal v; v.tag = NK_STR; v.u.s = s;
        return v;
    }
    return nk_add(nk_str_from_n(pfx, pfx_len), nk_std_to_string(b));
}

static inline NkVal nk_sub(NkVal a, NkVal b) {
    if (a.tag == NK_FLOAT && b.tag == NK_FLOAT) return nk_float(a.u.f - b.u.f);
    if (a.tag == NK_INT && b.tag == NK_INT) {
        int64_t r;
        if (__builtin_sub_overflow(a.u.i, b.u.i, &r)) nk_trap_rt("Desbordamiento de entero (Int overflow) en '-'");
        return nk_int(r);
    }
    nk_trap_rt("Error de tipos en nk_sub");
    return nk_unit();
}
static inline NkVal nk_mul(NkVal a, NkVal b) {
    if (a.tag == NK_FLOAT && b.tag == NK_FLOAT) return nk_float(a.u.f * b.u.f);
    if (a.tag == NK_INT && b.tag == NK_INT) {
        int64_t r;
        if (__builtin_mul_overflow(a.u.i, b.u.i, &r)) nk_trap_rt("Desbordamiento de entero (Int overflow) en '*'");
        return nk_int(r);
    }
    nk_trap_rt("Error de tipos en nk_mul");
    return nk_unit();
}
static inline NkVal nk_div(NkVal a, NkVal b) {
    if (a.tag == NK_FLOAT && b.tag == NK_FLOAT) return nk_float(a.u.f / b.u.f);
    if (a.tag != NK_INT || b.tag != NK_INT) nk_trap_rt("Error de tipos en nk_div");
    if (b.u.i == 0) nk_trap_rt("Division by zero");
    if (a.u.i == INT64_MIN && b.u.i == -1) nk_trap_rt("Desbordamiento de entero (INT64_MIN / -1)");
    return nk_int(a.u.i / b.u.i);
}
static inline NkVal nk_mod(NkVal a, NkVal b) {
    if (a.tag != NK_INT || b.tag != NK_INT) nk_trap_rt("Error de tipos en nk_mod");
    if (b.u.i == 0) nk_trap_rt("Módulo por cero");
    if (a.u.i == INT64_MIN && b.u.i == -1) return nk_int(0);
    return nk_int(a.u.i % b.u.i);
}
static inline NkVal nk_cmp_gt(NkVal a, NkVal b) {
    if (a.tag == NK_FLOAT && b.tag == NK_FLOAT) return nk_bool(a.u.f > b.u.f);
    if (a.tag == NK_INT && b.tag == NK_INT) return nk_bool(a.u.i > b.u.i);
    nk_trap_rt("Error de tipos en '>'");
    return nk_bool(false);
}
static inline NkVal nk_cmp_lt(NkVal a, NkVal b) {
    if (a.tag == NK_FLOAT && b.tag == NK_FLOAT) return nk_bool(a.u.f < b.u.f);
    if (a.tag == NK_INT && b.tag == NK_INT) return nk_bool(a.u.i < b.u.i);
    nk_trap_rt("Error de tipos en '<'");
    return nk_bool(false);
}
static inline NkVal nk_cmp_ge(NkVal a, NkVal b) {
    if (a.tag == NK_FLOAT && b.tag == NK_FLOAT) return nk_bool(a.u.f >= b.u.f);
    if (a.tag == NK_INT && b.tag == NK_INT) return nk_bool(a.u.i >= b.u.i);
    nk_trap_rt("Error de tipos en '>='");
    return nk_bool(false);
}
static inline NkVal nk_cmp_le(NkVal a, NkVal b) {
    if (a.tag == NK_FLOAT && b.tag == NK_FLOAT) return nk_bool(a.u.f <= b.u.f);
    if (a.tag == NK_INT && b.tag == NK_INT) return nk_bool(a.u.i <= b.u.i);
    nk_trap_rt("Error de tipos en '<='");
    return nk_bool(false);
}

static NkVal nk_list_new(size_t count, const NkVal* elems) {
    NkList* l = (NkList*)nk_xmalloc(sizeof(NkList));
    l->rc = 1;
    l->len = count;
    l->cap = count > 4 ? count : 4;
    l->items = (NkVal*)nk_xmalloc(sizeof(NkVal) * l->cap);
    for (size_t i = 0; i < count; i++) l->items[i] = elems[i];
    NkVal v; v.tag = NK_LIST; v.u.list = l;
    return v;
}

static void nk_list_push(NkVal* target, NkVal elem) {
    if (target->tag != NK_LIST) {
        nk_release(elem);
        nk_trap_rt("Error de tipos en nk_list_push (esperaba List)");
    }
    NkList* l = target->u.list;
    if (__atomic_load_n(&l->rc, __ATOMIC_ACQUIRE) > 1) {
        size_t new_cap = (l->len + 1) * 2;
        NkList* copy = (NkList*)nk_xmalloc(sizeof(NkList));
        copy->rc = 1;
        copy->len = l->len;
        copy->cap = new_cap;
        copy->items = (NkVal*)nk_xmalloc(sizeof(NkVal) * new_cap);
        for (size_t i = 0; i < l->len; i++) copy->items[i] = nk_retain(l->items[i]);
        if (__atomic_sub_fetch(&l->rc, 1, __ATOMIC_ACQ_REL) == 0) {
            for (size_t i = 0; i < l->len; i++) nk_release(l->items[i]);
            free(l->items);
            free(l);
        }
        target->u.list = copy;
        l = copy;
    } else if (l->len == l->cap) {
        l->cap = l->cap * 2 + 4;
        l->items = (NkVal*)nk_xrealloc(l->items, sizeof(NkVal) * l->cap);
    }
    l->items[l->len++] = elem;
}

static NkVal nk_list_index(NkVal base, NkVal idx) {
    if (base.tag == NK_MAP && idx.tag == NK_STR) {
        bool found = false;
        NkVal res = nk_std_map_get_checked(base, idx, &found);
        if (!found) nk_trap_rt("Clave de mapa no encontrada");
        return res;
    }
    if (base.tag != NK_LIST || idx.tag != NK_INT) {
        nk_release(base);
        nk_release(idx);
        nk_trap_rt("Error de tipos en indexación (esperaba List[Int] o Map[String])");
    }
    if (idx.u.i < 0 || (size_t)idx.u.i >= base.u.list->len) {
        fprintf(stderr, "Índice de lista fuera de rango: %lld\n", (long long)idx.u.i);
        nk_release(base);
        nk_release(idx);
        nk_trap_rt("Índice de lista fuera de rango");
    }
    NkVal item = nk_retain(base.u.list->items[idx.u.i]);
    nk_release(base);
    return item;
}

static NkVal nk_struct_new(const char* type_name, size_t count, const NkField* init) {
    NkStruct* st = (NkStruct*)malloc(sizeof(NkStruct));
    st->rc = 1;
    st->type_name = type_name;
    st->field_count = count;
    st->fields = count > 0 ? (NkField*)malloc(sizeof(NkField) * count) : NULL;
    for (size_t i = 0; i < count; i++) st->fields[i] = init[i];
    NkVal v; v.tag = NK_STRUCT; v.u.st = st;
    return v;
}

static NkVal nk_field_get(NkVal base, const char* field) {
    if (strcmp(field, "length") == 0) {
        if (base.tag == NK_STR) { size_t n = base.u.s->len; nk_release(base); return nk_int((int64_t)n); }
        if (base.tag == NK_LIST) { size_t n = base.u.list->len; nk_release(base); return nk_int((int64_t)n); }
        if (base.tag == NK_MAT) { size_t n = base.u.mat->rows * base.u.mat->cols; nk_release(base); return nk_int((int64_t)n); }
        if (base.tag == NK_MAP) { size_t n = base.u.map->len; nk_release(base); return nk_int((int64_t)n); }
    }
    if (base.tag == NK_STRUCT) {
        for (size_t i = 0; i < base.u.st->field_count; i++) {
            if (strcmp(base.u.st->fields[i].name, field) == 0) {
                NkVal res = nk_retain(base.u.st->fields[i].val);
                nk_release(base);
                return res;
            }
        }
    }
    fprintf(stderr, "Campo '%s' no encontrado\n", field);
    nk_release(base);
    nk_trap_rt("Campo no encontrado");
}

static inline NkVal nk_enum_new(const char* enum_name, const char* variant, size_t argc, const NkVal* args) {
    NkEnum* en = nk_enum_alloc_raw();
    en->enum_name = enum_name;
    en->variant = variant;
    en->argc = argc;
    if (argc == 0) {
        en->args = NULL;
    } else if (argc == 1) {
        en->inline_arg = args[0];
        en->args = &en->inline_arg;
    } else {
        en->args = (NkVal*)malloc(sizeof(NkVal) * argc);
        if (__builtin_expect(!en->args, 0)) { fprintf(stderr, "OOM NkEnum args\n"); exit(3); }
        for (size_t i = 0; i < argc; i++) en->args[i] = args[i];
    }
    NkVal v; v.tag = NK_ENUM; v.u.en = en;
    return v;
}

/* ================= Kernels Matriciales 2D Contiguos + Perceus Zero-Copy + SIMD ================= */

static NkMat* nk_mat_alloc(size_t r, size_t c) {
    NkMat* m = (NkMat*)nk_xmalloc(sizeof(NkMat));
    m->rc = 1;
    m->rows = r;
    m->cols = c;
    m->data = (double*)nk_xcalloc(r * c, sizeof(double));
    if (nk_track_live_mats) __atomic_add_fetch(&nk_live_mats, 1, __ATOMIC_RELAXED);
    return m;
}

static NkMat* nk_mat_into_mut(NkMat* m) {
    if (NK_RC_IS_UNIQUE(m)) {
        NK_REUSE_INC();
        return m;
    }
    NkMat* copy = nk_mat_alloc(m->rows, m->cols);
    memcpy(copy->data, m->data, m->rows * m->cols * sizeof(double));
    if (NK_RC_DEC_ZERO(m)) {
        free(m->data);
        free(m);
    }
    return copy;
}

static NkVal nk_std_matrix_zeros(NkVal r, NkVal c) {
    NkVal v; v.tag = NK_MAT; v.u.mat = nk_mat_alloc((size_t)r.u.i, (size_t)c.u.i); return v;
}

static NkVal nk_std_matrix_fill(NkVal r, NkVal c, NkVal val) {
    NkMat* m = nk_mat_alloc((size_t)r.u.i, (size_t)c.u.i);
    size_t total = m->rows * m->cols;
    double x = val.u.f;
    double* restrict dst = m->data;
    for (size_t i = 0; i < total; i++) dst[i] = x;
    NkVal v; v.tag = NK_MAT; v.u.mat = m; return v;
}

static NkVal nk_std_matrix_identity(NkVal n) {
    size_t dim = (size_t)n.u.i;
    NkMat* m = nk_mat_alloc(dim, dim);
    for (size_t i = 0; i < dim; i++) m->data[i * dim + i] = 1.0;
    NkVal v; v.tag = NK_MAT; v.u.mat = m; return v;
}

static NkVal nk_std_matrix_from_list(NkVal r, NkVal c, NkVal list) {
    size_t rows = (size_t)r.u.i, cols = (size_t)c.u.i;
    NkMat* m = nk_mat_alloc(rows, cols);
    for (size_t i = 0; i < rows * cols; i++) {
        NkVal it = list.u.list->items[i];
        m->data[i] = (it.tag == NK_FLOAT) ? it.u.f : (double)it.u.i;
    }
    nk_release(list);
    NkVal v; v.tag = NK_MAT; v.u.mat = m; return v;
}

static NkVal nk_std_matrix_rows(NkVal m) {
    int64_t r = (int64_t)m.u.mat->rows; nk_release(m); return nk_int(r);
}
static NkVal nk_std_matrix_cols(NkVal m) {
    int64_t c = (int64_t)m.u.mat->cols; nk_release(m); return nk_int(c);
}
static NkVal nk_std_matrix_get(NkVal m, NkVal r, NkVal c) {
    double val = m.u.mat->data[(size_t)r.u.i * m.u.mat->cols + (size_t)c.u.i];
    nk_release(m);
    return nk_float(val);
}
static NkVal nk_std_matrix_set(NkVal m, NkVal r, NkVal c, NkVal val) {
    NkMat* mut_m = nk_mat_into_mut(m.u.mat);
    mut_m->data[(size_t)r.u.i * mut_m->cols + (size_t)c.u.i] = val.u.f;
    NkVal v; v.tag = NK_MAT; v.u.mat = mut_m; return v;
}
static NkVal nk_std_matrix_scale(NkVal m, NkVal factor) {
    NkMat* mut_m = nk_mat_into_mut(m.u.mat);
    size_t total = mut_m->rows * mut_m->cols;
    double f = factor.u.f;
    double* restrict dst = mut_m->data;
    for (size_t i = 0; i < total; i++) dst[i] *= f;
    NkVal v; v.tag = NK_MAT; v.u.mat = mut_m; return v;
}
static NkVal nk_std_matrix_relu(NkVal m) {
    NkMat* mut_m = nk_mat_into_mut(m.u.mat);
    size_t total = mut_m->rows * mut_m->cols;
    double* restrict dst = mut_m->data;
    for (size_t i = 0; i < total; i++) dst[i] = dst[i] < 0.0 ? 0.0 : dst[i];
    NkVal v; v.tag = NK_MAT; v.u.mat = mut_m; return v;
}
static NkVal nk_std_matrix_add(NkVal a, NkVal b) {
    NkMat* mut_a = nk_mat_into_mut(a.u.mat);
    size_t total = mut_a->rows * mut_a->cols;
    double* restrict dst = mut_a->data;
    const double* restrict src = b.u.mat->data;
    for (size_t i = 0; i < total; i++) dst[i] += src[i];
    nk_release(b);
    NkVal v; v.tag = NK_MAT; v.u.mat = mut_a; return v;
}
static NkVal nk_std_matrix_sub(NkVal a, NkVal b) {
    NkMat* mut_a = nk_mat_into_mut(a.u.mat);
    size_t total = mut_a->rows * mut_a->cols;
    double* restrict dst = mut_a->data;
    const double* restrict src = b.u.mat->data;
    for (size_t i = 0; i < total; i++) dst[i] -= src[i];
    nk_release(b);
    NkVal v; v.tag = NK_MAT; v.u.mat = mut_a; return v;
}
static NkVal nk_std_matrix_hadamard(NkVal a, NkVal b) {
    NkMat* mut_a = nk_mat_into_mut(a.u.mat);
    size_t total = mut_a->rows * mut_a->cols;
    double* restrict dst = mut_a->data;
    const double* restrict src = b.u.mat->data;
    for (size_t i = 0; i < total; i++) dst[i] *= src[i];
    nk_release(b);
    NkVal v; v.tag = NK_MAT; v.u.mat = mut_a; return v;
}
static NkVal nk_std_matrix_matmul(NkVal va, NkVal vb) {
    size_t M = va.u.mat->rows, K = va.u.mat->cols, N = vb.u.mat->cols;
    NkMat* out = nk_mat_alloc(M, N);
    const double* restrict A = va.u.mat->data;
    const double* restrict B = vb.u.mat->data;
    double* restrict C = out->data;
    const size_t T = 32;
    for (size_t ii = 0; ii < M; ii += T) {
        size_t i_end = (ii + T < M) ? (ii + T) : M;
        for (size_t kk = 0; kk < K; kk += T) {
            size_t k_end = (kk + T < K) ? (kk + T) : K;
            for (size_t jj = 0; jj < N; jj += T) {
                size_t j_end = (jj + T < N) ? (jj + T) : N;
                for (size_t i = ii; i < i_end; i++) {
                    double* restrict c_row = C + i * N;
                    for (size_t k = kk; k < k_end; k++) {
                        double a_ik = A[i * K + k];
                        const double* restrict b_row = B + k * N;
                        for (size_t j = jj; j < j_end; j++) {
                            c_row[j] += a_ik * b_row[j];
                        }
                    }
                }
            }
        }
    }
    nk_release(va); nk_release(vb);
    NkVal v; v.tag = NK_MAT; v.u.mat = out; return v;
}
static NkVal nk_std_matrix_transpose(NkVal m) {
    size_t R = m.u.mat->rows, C = m.u.mat->cols;
    NkMat* out = nk_mat_alloc(C, R);
    for (size_t r = 0; r < R; r++) {
        for (size_t c = 0; c < C; c++) out->data[c * R + r] = m.u.mat->data[r * C + c];
    }
    nk_release(m);
    NkVal v; v.tag = NK_MAT; v.u.mat = out; return v;
}
static NkVal nk_std_matrix_sum(NkVal m) {
    size_t total = m.u.mat->rows * m.u.mat->cols;
    const double* restrict p = m.u.mat->data;
    double acc0 = 0.0, acc1 = 0.0, acc2 = 0.0, acc3 = 0.0;
    size_t i = 0;
    for (; i + 3 < total; i += 4) {
        acc0 += p[i]; acc1 += p[i+1]; acc2 += p[i+2]; acc3 += p[i+3];
    }
    double sum = (acc0 + acc1) + (acc2 + acc3);
    for (; i < total; i++) sum += p[i];
    nk_release(m);
    return nk_float(sum);
}
static NkVal nk_std_matrix_dot(NkVal a, NkVal b) {
    size_t total = a.u.mat->rows * a.u.mat->cols;
    const double* restrict pa = a.u.mat->data;
    const double* restrict pb = b.u.mat->data;
    double acc0 = 0.0, acc1 = 0.0, acc2 = 0.0, acc3 = 0.0;
    size_t i = 0;
    for (; i + 3 < total; i += 4) {
        acc0 += pa[i] * pb[i]; acc1 += pa[i+1] * pb[i+1];
        acc2 += pa[i+2] * pb[i+2]; acc3 += pa[i+3] * pb[i+3];
    }
    double dot = (acc0 + acc1) + (acc2 + acc3);
    for (; i < total; i++) dot += pa[i] * pb[i];
    nk_release(a); nk_release(b);
    return nk_float(dot);
}

/* ================= Primitivas Base y Conversión ================= */

static NkVal nk_std_assert(NkVal cond, NkVal msg) {
    if (cond.tag != NK_BOOL || !cond.u.b) {
        const char* message = (msg.tag == NK_STR && msg.u.s) ? msg.u.s->data : "Assertion failed";
        fprintf(stderr, "Assertion failed: %s\n", message);
        nk_trace_dump();
        snprintf(nk_task_err_buf, sizeof(nk_task_err_buf), "%s", message);
        nk_release(cond);
        nk_release(msg);
        nk_sync_abort_active();
        if (nk_task_jmp_active) {
            nk_task_err = nk_task_err_buf;
            longjmp(nk_task_jmp, 2);
        }
        exit(2);
    }
    nk_release(cond);
    nk_release(msg);
    return nk_unit();
}

static NkVal nk_std_to_string(NkVal v) {
    char buf[64];
    switch (v.tag) {
        case NK_INT: return nk_str_from_i64(v.u.i);
        case NK_FLOAT:
            if (floor(v.u.f) == v.u.f && fabs(v.u.f) < 1e15) {
                snprintf(buf, sizeof(buf), "%.0f", v.u.f);
            } else {
                snprintf(buf, sizeof(buf), "%.15g", v.u.f);
            }
            return nk_str_lit(buf);
        case NK_BOOL: return nk_str_lit(v.u.b ? "true" : "false");
        case NK_STR: return v;
        case NK_UNIT: return nk_str_lit("()");
        default: nk_release(v); return nk_str_lit("<obj>");
    }
}

static NkVal nk_std_to_int(NkVal v) {
    if (v.tag == NK_INT) return v;
    if (v.tag == NK_FLOAT) return nk_int((int64_t)v.u.f);
    if (v.tag == NK_BOOL) return nk_int(v.u.b ? 1 : 0);
    if (v.tag == NK_STR) { int64_t n = strtoll(v.u.s->data, NULL, 10); nk_release(v); return nk_int(n); }
    return nk_int(0);
}

static NkVal nk_std_to_float(NkVal v) {
    if (v.tag == NK_FLOAT) return v;
    if (v.tag == NK_INT) return nk_float((double)v.u.i);
    if (v.tag == NK_STR) { double n = strtod(v.u.s->data, NULL); nk_release(v); return nk_float(n); }
    return nk_float(0.0);
}

static NkVal nk_std_str_starts_with(NkVal s, NkVal pfx) {
    bool ok = s.u.s->len >= pfx.u.s->len && memcmp(s.u.s->data, pfx.u.s->data, pfx.u.s->len) == 0;
    nk_release(s); nk_release(pfx);
    return nk_bool(ok);
}

static NkVal nk_std_str_slice(NkVal s, NkVal start, NkVal end) {
    size_t len = s.u.s->len;
    size_t st = start.u.i < 0 ? 0 : ((size_t)start.u.i > len ? len : (size_t)start.u.i);
    size_t en = end.u.i < 0 ? 0 : ((size_t)end.u.i > len ? len : (size_t)end.u.i);
    if (en < st) en = st;
    NkVal out = nk_str_from_n(s.u.s->data + st, en - st);
    nk_release(s);
    return out;
}

static void nk_print_val(NkVal v, bool newline) {
    switch (v.tag) {
        case NK_INT: printf("%lld", (long long)v.u.i); break;
        case NK_FLOAT: printf("%.15g", v.u.f); break;
        case NK_BOOL: printf("%s", v.u.b ? "true" : "false"); break;
        case NK_STR: printf("%s", v.u.s->data); break;
        case NK_UNIT: break;
        default: printf("<object>"); break;
    }
    if (newline && v.tag != NK_UNIT) printf("\n");
}

static NkVal nk_std_print(NkVal v) {
    nk_print_val(v, true);
    if (v.tag == NK_UNIT) printf("()\n");
    fflush(stdout);
    nk_release(v);
    return nk_unit();
}

/* ================= Native Map[String, V] — O(1) FxHash64 Table + COW ================= */

static inline uint64_t nk_hash_val(NkVal k) {
    uint64_t h = 0x9e3779b97f4a7c15ULL;
    if (k.tag == NK_STR) {
        const unsigned char* p = (const unsigned char*)k.u.s->data;
        size_t len = k.u.s->len;
        h ^= (uint64_t)len;
        while (len >= 8) {
            uint64_t w;
            memcpy(&w, p, 8);
            h = (h ^ w) * 0x517cc1b727220a95ULL;
            p += 8;
            len -= 8;
        }
        if (len >= 4) {
            uint32_t w4;
            memcpy(&w4, p, 4);
            h = (h ^ (uint64_t)w4) * 0x517cc1b727220a95ULL;
            p += 4;
            len -= 4;
        }
        while (len > 0) {
            h = (h ^ (uint64_t)(*p++)) * 0x517cc1b727220a95ULL;
            len--;
        }
        h ^= h >> 33;
        h *= 0xff51afd7ed558ccdULL;
        h ^= h >> 33;
        return h;
    } else if (k.tag == NK_INT) {
        uint64_t x = (uint64_t)k.u.i;
        x = (x ^ (x >> 30)) * 0xbf58476d1ce4e5b9ULL;
        x = (x ^ (x >> 27)) * 0x94d049bb133111ebULL;
        return x ^ (x >> 31);
    } else {
        return (h ^ (uint64_t)k.tag) * 0x517cc1b727220a95ULL;
    }
}

static inline bool nk_key_eq_fast(NkVal a, NkVal b) {
    if (__builtin_expect(a.tag == NK_STR && b.tag == NK_STR, 1)) {
        const NkStr* sa = a.u.s;
        const NkStr* sb = b.u.s;
        return sa->len == sb->len && memcmp(sa->data, sb->data, sa->len) == 0;
    }
    return nk_val_eq(a, b);
}

static NkVal nk_std_map_new(void) {
    NkMap* m = (NkMap*)nk_xmalloc(sizeof(NkMap));
    m->rc = 1;
    m->len = 0;
    m->tombstones = 0;
    m->cap = 32;
    m->ctrl = (uint8_t*)nk_xcalloc(m->cap, 1);
    m->entries = (NkMapEntry*)nk_xmalloc(m->cap * sizeof(NkMapEntry));
    NkVal v; v.tag = NK_MAP; v.u.map = m;
    return v;
}

static void nk_map_rehash(NkMap* m, size_t new_cap) {
    uint8_t* old_ctrl = m->ctrl;
    NkMapEntry* old_entries = m->entries;
    size_t old_cap = m->cap;
    uint8_t* next_ctrl = (uint8_t*)nk_xcalloc(new_cap, 1);
    NkMapEntry* next_entries = (NkMapEntry*)nk_xmalloc(new_cap * sizeof(NkMapEntry));
    size_t mask = new_cap - 1;
    for (size_t i = 0; i < old_cap; i++) {
        uint8_t c = old_ctrl[i];
        if (c >= 0x80u) {
            size_t idx = (size_t)old_entries[i].hash & mask;
            while (next_ctrl[idx] != NK_MAP_EMPTY) idx = (idx + 1) & mask;
            next_ctrl[idx] = c;
            next_entries[idx] = old_entries[i];
        }
    }
    free(old_ctrl);
    free(old_entries);
    m->ctrl = next_ctrl;
    m->entries = next_entries;
    m->cap = new_cap;
    m->tombstones = 0;
}

static inline NkMap* nk_map_ensure_unique(NkVal* mv) {
    if (__builtin_expect(mv->tag != NK_MAP, 0)) nk_trap_rt("Error de tipos en Map (esperaba Map)");
    NkMap* m = mv->u.map;
    if (__builtin_expect(NK_RC_IS_UNIQUE(m), 1)) {
        NK_REUSE_INC();
        return m;
    }
    NkMap* copy = (NkMap*)nk_xmalloc(sizeof(NkMap));
    copy->rc = 1;
    copy->len = m->len;
    copy->tombstones = 0;
    copy->cap = m->cap >= 16 ? m->cap : 16;
    copy->ctrl = (uint8_t*)nk_xcalloc(copy->cap, 1);
    copy->entries = (NkMapEntry*)nk_xmalloc(copy->cap * sizeof(NkMapEntry));
    size_t mask = copy->cap - 1;
    for (size_t i = 0; i < m->cap; i++) {
        uint8_t c = m->ctrl[i];
        if (c >= 0x80u) {
            size_t idx = (size_t)m->entries[i].hash & mask;
            while (copy->ctrl[idx] != NK_MAP_EMPTY) idx = (idx + 1) & mask;
            copy->ctrl[idx] = c;
            copy->entries[idx].hash = m->entries[i].hash;
            copy->entries[idx].key = nk_retain(m->entries[i].key);
            copy->entries[idx].val = nk_retain(m->entries[i].val);
        }
    }
    if (NK_RC_DEC_ZERO(m)) {
        for (size_t i = 0; i < m->cap; i++) {
            if (m->ctrl[i] >= 0x80u) {
                nk_release(m->entries[i].key);
                nk_release(m->entries[i].val);
            }
        }
        free(m->ctrl);
        free(m->entries);
        free(m);
    }
    mv->u.map = copy;
    return copy;
}

static inline bool nk_map_find_slot(const NkMap* m, NkVal key, uint64_t h, size_t* slot_out) {
    size_t mask = m->cap - 1;
    size_t idx = (size_t)h & mask;
    uint8_t tag = nk_map_h2(h);
    const uint8_t* ctrl = m->ctrl;
    const NkMapEntry* entries = m->entries;
    for (;;) {
        uint8_t c = ctrl[idx];
        if (c == tag && entries[idx].hash == h && nk_key_eq_fast(entries[idx].key, key)) {
            *slot_out = idx;
            return true;
        }
        if (c == NK_MAP_EMPTY) return false;
        idx = (idx + 1) & mask;
    }
}

static inline NkVal nk_std_map_set(NkVal mv, NkVal key, NkVal val) {
    if (__builtin_expect(mv.tag != NK_MAP, 0)) {
        nk_release(mv); nk_release(key); nk_release(val);
        nk_trap_rt("Error de tipos en Map (esperaba Map)");
    }
    NkMap* m = nk_map_ensure_unique(&mv);
    if (__builtin_expect((m->len + m->tombstones + 1) * 4 >= m->cap * 3, 0)) {
        size_t new_cap = (m->len * 2 >= m->cap) ? (m->cap * 2) : m->cap;
        if (new_cap < 32) new_cap = 32;
        nk_map_rehash(m, new_cap);
    }
    uint64_t h = nk_hash_val(key);
    uint8_t tag = nk_map_h2(h);
    size_t mask = m->cap - 1;
    size_t idx = (size_t)h & mask;
    size_t first_tomb = m->cap;
    uint8_t* ctrl = m->ctrl;
    NkMapEntry* entries = m->entries;
    for (;;) {
        uint8_t c = ctrl[idx];
        if (c == NK_MAP_EMPTY) {
            size_t target = (first_tomb < m->cap) ? first_tomb : idx;
            if (first_tomb < m->cap) m->tombstones--;
            ctrl[target] = tag;
            entries[target].hash = h;
            entries[target].key = key;
            entries[target].val = val;
            m->len++;
            return mv;
        }
        if (c == NK_MAP_TOMB && first_tomb == m->cap) {
            first_tomb = idx;
        } else if (c == tag && entries[idx].hash == h && nk_key_eq_fast(entries[idx].key, key)) {
            nk_release(entries[idx].val);
            entries[idx].val = val;
            nk_release(key);
            return mv;
        }
        idx = (idx + 1) & mask;
    }
}

static NkVal nk_std_map_get_checked(NkVal mv, NkVal key, bool* found_out) {
    if (__builtin_expect(mv.tag != NK_MAP, 0)) {
        nk_release(mv);
        nk_release(key);
        nk_trap_rt("Error de tipos en map_get");
    }
    uint64_t h = nk_hash_val(key);
    size_t slot = 0;
    if (nk_map_find_slot(mv.u.map, key, h, &slot)) {
        NkVal res = nk_retain(mv.u.map->entries[slot].val);
        nk_release(mv); nk_release(key);
        *found_out = true;
        return res;
    }
    nk_release(mv); nk_release(key);
    *found_out = false;
    return nk_unit();
}

static inline NkVal nk_std_map_get(NkVal mv, NkVal key, NkVal def) {
    if (__builtin_expect(mv.tag != NK_MAP, 0)) {
        nk_release(mv);
        nk_release(key);
        nk_release(def);
        nk_trap_rt("Error de tipos en map_get");
    }
    uint64_t h = nk_hash_val(key);
    size_t slot = 0;
    if (__builtin_expect(nk_map_find_slot(mv.u.map, key, h, &slot), 1)) {
        NkVal res = nk_retain(mv.u.map->entries[slot].val);
        nk_release(mv); nk_release(key); nk_release(def);
        return res;
    }
    nk_release(mv); nk_release(key);
    return def;
}

static NkVal nk_std_map_has(NkVal mv, NkVal key) {
    if (mv.tag != NK_MAP) {
        nk_release(mv); nk_release(key);
        nk_trap_rt("Error de tipos en map_has");
    }
    uint64_t h = nk_hash_val(key);
    size_t slot = 0;
    bool found = nk_map_find_slot(mv.u.map, key, h, &slot);
    nk_release(mv); nk_release(key);
    return nk_bool(found);
}

static NkVal nk_std_map_remove(NkVal mv, NkVal key) {
    if (mv.tag != NK_MAP) {
        nk_release(mv); nk_release(key);
        nk_trap_rt("Error de tipos en Map (esperaba Map)");
    }
    NkMap* m = nk_map_ensure_unique(&mv);
    uint64_t h = nk_hash_val(key);
    size_t slot = 0;
    if (nk_map_find_slot(m, key, h, &slot)) {
        nk_release(m->entries[slot].key);
        nk_release(m->entries[slot].val);
        m->ctrl[slot] = NK_MAP_TOMB;
        m->len--;
        m->tombstones++;
    }
    nk_release(key);
    return mv;
}

static NkVal nk_std_map_keys(NkVal mv) {
    if (mv.tag != NK_MAP) {
        nk_release(mv);
        nk_trap_rt("Error de tipos en map_keys");
    }
    NkVal list = nk_list_new(0, NULL);
    for (size_t i = 0; i < mv.u.map->cap; i++) {
        if (mv.u.map->ctrl[i] >= 0x80u) {
            nk_list_push(&list, nk_retain(mv.u.map->entries[i].key));
        }
    }
    nk_release(mv);
    return list;
}

static NkVal nk_std_map_values(NkVal mv) {
    if (mv.tag != NK_MAP) {
        nk_release(mv);
        nk_trap_rt("Error de tipos en map_values");
    }
    NkVal list = nk_list_new(0, NULL);
    for (size_t i = 0; i < mv.u.map->cap; i++) {
        if (mv.u.map->ctrl[i] >= 0x80u) {
            nk_list_push(&list, nk_retain(mv.u.map->entries[i].val));
        }
    }
    nk_release(mv);
    return list;
}

static NkVal nk_std_map_len(NkVal mv) {
    if (mv.tag != NK_MAP) {
        nk_release(mv);
        nk_trap_rt("Error de tipos en map_len");
    }
    int64_t n = (int64_t)mv.u.map->len;
    nk_release(mv);
    return nk_int(n);
}

/* ================= Native Zero-Copy RFC 8259 JSON Engine (Phase 19.3) ================= */

static inline void nk_json_skip_ws(const char* s, size_t len, size_t* p) {
    while (*p < len) {
        unsigned char c = (unsigned char)s[*p];
        if (c == ' ' || c == '\t' || c == '\n' || c == '\r') (*p)++;
        else break;
    }
}

static unsigned nk_json_hex4(const char* s) {
    unsigned cp = 0;
    for (int i = 0; i < 4; i++) {
        unsigned c = (unsigned char)s[i];
        cp = cp * 16 + (c <= '9' ? c - '0' : (c | 32) - 'a' + 10);
    }
    return cp;
}

static inline bool nk_json_scan_str(const char* s, size_t len, size_t* p) {
    if (*p >= len || s[*p] != '"') return false;
    bool needs_low = false;
    (*p)++;
    while (*p < len) {
        unsigned char c = (unsigned char)s[*p];
        if (needs_low && (c != '\\' || *p + 1 >= len || s[*p+1] != 'u')) return false;
        if (c == '"') { (*p)++; return true; }
        if (c == '\\') {
            (*p)++;
            if (*p >= len) return false;
            unsigned char e = (unsigned char)s[*p];
            if (e == '"' || e == '\\' || e == '/' || e == 'b' || e == 'f' || e == 'n' || e == 'r' || e == 't') {
                (*p)++;
            } else if (e == 'u') {
                if (*p + 4 >= len) return false;
                for (int k = 1; k <= 4; k++) {
                    unsigned char h = (unsigned char)s[*p + k];
                    bool is_hex = (h >= '0' && h <= '9') || (h >= 'a' && h <= 'f') || (h >= 'A' && h <= 'F');
                    if (!is_hex) return false;
                }
                unsigned cp = nk_json_hex4(s + *p + 1);
                if (needs_low != (cp >= 0xdc00 && cp <= 0xdfff)) return false;
                needs_low = cp >= 0xd800 && cp <= 0xdbff;
                *p += 5;
            } else {
                return false;
            }
            continue;
        }
        if (c < 0x20) return false;
        (*p)++;
    }
    return false;
}

static bool nk_json_scan_val(const char* s, size_t len, size_t* p, int depth) {
    if (depth > 128) return false;
    nk_json_skip_ws(s, len, p);
    if (*p >= len) return false;
    char c = s[*p];
    if (c == '"') return nk_json_scan_str(s, len, p);
    if (c == '{') {
        (*p)++;
        nk_json_skip_ws(s, len, p);
        if (*p < len && s[*p] == '}') { (*p)++; return true; }
        for (;;) {
            nk_json_skip_ws(s, len, p);
            if (!nk_json_scan_str(s, len, p)) return false;
            nk_json_skip_ws(s, len, p);
            if (*p >= len || s[*p] != ':') return false;
            (*p)++;
            if (!nk_json_scan_val(s, len, p, depth + 1)) return false;
            nk_json_skip_ws(s, len, p);
            if (*p >= len) return false;
            if (s[*p] == ',') { (*p)++; continue; }
            if (s[*p] == '}') { (*p)++; return true; }
            return false;
        }
    }
    if (c == '[') {
        (*p)++;
        nk_json_skip_ws(s, len, p);
        if (*p < len && s[*p] == ']') { (*p)++; return true; }
        for (;;) {
            if (!nk_json_scan_val(s, len, p, depth + 1)) return false;
            nk_json_skip_ws(s, len, p);
            if (*p >= len) return false;
            if (s[*p] == ',') { (*p)++; continue; }
            if (s[*p] == ']') { (*p)++; return true; }
            return false;
        }
    }
    if (c == 't') {
        if (*p + 4 <= len && memcmp(s + *p, "true", 4) == 0) { *p += 4; return true; }
        return false;
    }
    if (c == 'f') {
        if (*p + 5 <= len && memcmp(s + *p, "false", 5) == 0) { *p += 5; return true; }
        return false;
    }
    if (c == 'n') {
        if (*p + 4 <= len && memcmp(s + *p, "null", 4) == 0) { *p += 4; return true; }
        return false;
    }
    if (c == '-' || (c >= '0' && c <= '9')) {
        if (s[*p] == '-') (*p)++;
        if (*p >= len || !(s[*p] >= '0' && s[*p] <= '9')) return false;
        if (s[*p] == '0') { (*p)++; }
        else { while (*p < len && s[*p] >= '0' && s[*p] <= '9') (*p)++; }
        if (*p < len && s[*p] == '.') {
            (*p)++;
            if (*p >= len || !(s[*p] >= '0' && s[*p] <= '9')) return false;
            while (*p < len && s[*p] >= '0' && s[*p] <= '9') (*p)++;
        }
        if (*p < len && (s[*p] == 'e' || s[*p] == 'E')) {
            (*p)++;
            if (*p < len && (s[*p] == '+' || s[*p] == '-')) (*p)++;
            if (*p >= len || !(s[*p] >= '0' && s[*p] <= '9')) return false;
            while (*p < len && s[*p] >= '0' && s[*p] <= '9') (*p)++;
        }
        return true;
    }
    return false;
}

// The scanner has already checked the escape syntax. Compare decoded keys
// without allocating or depending on the process locale.
static bool nk_json_key_equal(const char* s, size_t n, const char* key, size_t len) {
    if (!memchr(s, '\\', n)) return n == len && !memcmp(s, key, n);
    size_t j = 0;
    for (size_t i = 0; i < n; i++) {
        unsigned char c = s[i];
        if (c == '\\') {
            c = s[++i];
            switch (c) {
                case 'n': c = '\n'; break;
                case 't': c = '\t'; break;
                case 'r': c = '\r'; break;
                case 'b': c = '\b'; break;
                case 'f': c = '\f'; break;
                case 'u': {
                    unsigned cp = nk_json_hex4(s + i + 1);
                    i += 4;
                    if (cp >= 0xd800 && cp <= 0xdbff) {
                        if (n - i <= 6 || s[i+1] != '\\' || s[i+2] != 'u') return false;
                        unsigned low = nk_json_hex4(s + i + 3);
                        if (low < 0xdc00 || low > 0xdfff) return false;
                        cp = 0x10000 + ((cp - 0xd800) << 10) + low - 0xdc00;
                        i += 6;
                    }
                    if (cp < 128) { c = cp; break; }
                    unsigned extra = cp < 0x800 ? 1 : cp < 0x10000 ? 2 : 3;
                    unsigned lead = extra == 1 ? 0xc0 : extra == 2 ? 0xe0 : 0xf0;
                    if (len - j <= extra || (unsigned char)key[j++] != (lead | (cp >> (6 * extra)))) return false;
                    while (extra) {
                        extra--;
                        if ((unsigned char)key[j++] != (0x80 | ((cp >> (6 * extra)) & 63))) return false;
                    }
                    continue;
                }
            }
        }
        if (j == len || (unsigned char)key[j++] != c) return false;
    }
    return j == len;
}

static bool nk_json_find_field(const char* s, size_t len, const char* key, size_t key_len, size_t* vstart, size_t* vend) {
    size_t p = 0;
    bool found = false;
    nk_json_skip_ws(s, len, &p);
    if (p >= len || s[p] != '{') return false;
    p++;
    nk_json_skip_ws(s, len, &p);
    if (p < len && s[p] == '}') return false;
    for (;;) {
        nk_json_skip_ws(s, len, &p);
        if (p >= len || s[p] != '"') return false;
        size_t ks = p + 1;
        if (!nk_json_scan_str(s, len, &p)) return false;
        size_t ke = p - 1;
        nk_json_skip_ws(s, len, &p);
        if (p >= len || s[p] != ':') return false;
        p++;
        nk_json_skip_ws(s, len, &p);
        size_t vs = p;
        if (!nk_json_scan_val(s, len, &p, 0)) return false;
        size_t ve = p;
        if (nk_json_key_equal(s + ks, ke - ks, key, key_len)) {
            *vstart = vs;
            *vend = ve;
            found = true; // Last matching key wins, as in the VM.
        }
        nk_json_skip_ws(s, len, &p);
        if (p < len && s[p] == ',') { p++; continue; }
        return found;
    }
}

static NkVal nk_std_json_parse(NkVal raw) {
    if (__builtin_expect(raw.tag != NK_STR, 0)) {
        nk_release(raw);
        NkVal args[1] = { nk_str_lit("invalid JSON") };
        return nk_enum_new("JsonParseResult", "JsonInvalid", 1, args);
    }
    size_t pos = 0;
    size_t len = raw.u.s->len;
    bool ok = nk_json_scan_val(raw.u.s->data, len, &pos, 0);
    if (ok) {
        nk_json_skip_ws(raw.u.s->data, len, &pos);
        ok = (pos == len);
    }
    if (ok) {
        NkVal args[1] = { raw };
        return nk_enum_new("JsonParseResult", "JsonOk", 1, args);
    }
    nk_release(raw);
    NkVal args[1] = { nk_str_lit("invalid JSON") };
    return nk_enum_new("JsonParseResult", "JsonInvalid", 1, args);
}

// Input is one validated JSON token. Only the first 19 significant digits
// can contribute to an i64. Count trailing zeros without expanding exponents.
static bool nk_json_exact_int(const char* s, size_t n, int64_t* out) {
    if (!n) return false;
    bool neg = s[0] == '-';
    size_t i = neg ? 1 : 0;
    if (i == n || s[i] < '0' || s[i] > '9') return false;
    unsigned char digits[19];
    size_t count = 0, last = 0, fraction = 0;
    bool decimal = false;
    for (; i < n && s[i] != 'e' && s[i] != 'E'; i++) {
        if (s[i] == '.') { decimal = true; continue; }
        if (decimal) fraction++;
        if (!count && s[i] == '0') continue;
        if (count < sizeof digits) digits[count] = s[i] - '0';
        count++;
        if (s[i] != '0') last = count;
    }
    if (!count) { *out = 0; return true; }
    size_t exp = 0;
    bool negative_exp = false;
    if (i < n) {
        i++;
        negative_exp = s[i] == '-';
        if (negative_exp || s[i] == '+') i++;
        for (; i < n; i++) {
            if (exp > (SIZE_MAX - 9) / 10) return false;
            exp = exp * 10 + (s[i] - '0');
        }
    }
    size_t shift = negative_exp ? fraction : count;
    if (exp > SIZE_MAX - shift) return false;
    if (negative_exp) fraction += exp;
    else count += exp;
    if (count <= fraction || count - fraction > 19 || count - fraction < last) return false;
    uint64_t magnitude = 0;
    for (size_t k = 0; k < count - fraction; k++)
        magnitude = magnitude * 10 + (k < last ? digits[k] : 0);
    if (magnitude > (uint64_t)INT64_MAX + (unsigned)neg) return false;
    *out = magnitude > INT64_MAX ? INT64_MIN : neg ? -(int64_t)magnitude : (int64_t)magnitude;
    return true;
}

static NkVal nk_std_jdoc_int(NkVal doc, NkVal key) {
    size_t vs, ve;
    int64_t value = 0;
    bool found = doc.tag == NK_STR && key.tag == NK_STR &&
        nk_json_find_field(doc.u.s->data, doc.u.s->len, key.u.s->data, key.u.s->len, &vs, &ve);
    const char* error = NULL;
    if (!found) error = "jdoc_int: missing field";
    else {
        const char* token = doc.u.s->data + vs;
        if (*token == 'n') error = "jdoc_int: null";
        else if (*token != '-' && (*token < '0' || *token > '9')) error = "jdoc_int: wrong type";
        else if (!nk_json_exact_int(token, ve - vs, &value)) error = "jdoc_int: expected an exact signed 64-bit integer";
    }
    nk_release(doc);
    nk_release(key);
    if (error) nk_trap_rt(error);
    return nk_int(value);
}

static NkVal nk_std_jdoc_str(NkVal doc, NkVal key) {
    NkVal out = nk_str_from_n("", 0);
    if (doc.tag == NK_STR && key.tag == NK_STR) {
        size_t vs = 0, ve = 0;
        if (nk_json_find_field(doc.u.s->data, doc.u.s->len, key.u.s->data, key.u.s->len, &vs, &ve)) {
            if (ve >= vs + 2 && doc.u.s->data[vs] == '"' && doc.u.s->data[ve - 1] == '"') {
                const char* src = doc.u.s->data + vs + 1;
                size_t slen = (ve - vs) - 2;
                if (!memchr(src, '\\', slen)) {
                    nk_release(out);
                    out = nk_str_from_n(src, slen);
                } else {
                    char* tmp = (char*)nk_xmalloc(slen + 1);
                    size_t w = 0;
                    for (size_t i = 0; i < slen; i++) {
                        if (src[i] == '\\' && i + 1 < slen) {
                            i++;
                            switch (src[i]) {
                                case 'n': tmp[w++] = '\n'; break;
                                case 'r': tmp[w++] = '\r'; break;
                                case 't': tmp[w++] = '\t'; break;
                                case '"': tmp[w++] = '"'; break;
                                case '\\': tmp[w++] = '\\'; break;
                                case '/': tmp[w++] = '/'; break;
                                default: tmp[w++] = src[i]; break;
                            }
                        } else {
                            tmp[w++] = src[i];
                        }
                    }
                    nk_release(out);
                    out = nk_str_from_n(tmp, w);
                    free(tmp);
                }
            }
        }
    }
    nk_release(doc);
    nk_release(key);
    return out;
}
"#;

/// Declaraciones C ABI opcionales enlazadas con `libnokyma_rt_cabi.a` cuando un programa AOT
/// utiliza primitivas de runtime empresarial (`Money`, `i18n`, `Clock`, `HTTP`).
pub const C11_RT_CABI_BRIDGE: &str = r#"
/* ================= Full-Stack Native AOT Bridge (libnokyma_rt_cabi.a) ================= */
extern void nk_cabi_str_free(char* ptr);
extern char* nk_cabi_money_format(const char* locale, int64_t minor, const char* currency, const char* style);
extern char* nk_cabi_i18n_format_iso8601(int64_t ms, const char* tz);
extern char* nk_cabi_http_get(const char* url);
extern int64_t nk_cabi_http_bind(const char* addr);
extern char* nk_cabi_http_local_addr(int64_t handle);
extern char* nk_cabi_http_serve_once(int64_t handle, int64_t status, const char* body);
extern void nk_cabi_http_close(int64_t handle);

static NkVal nk_cabi_take_str(char* raw) {
    if (!raw) return nk_str_lit("");
    NkVal s = nk_str_lit(raw);
    nk_cabi_str_free(raw);
    return s;
}

static NkVal nk_std_http_aot_bind(NkVal addr) {
    int64_t h = nk_cabi_http_bind(addr.u.s->data);
    nk_release(addr);
    return nk_int(h);
}

static NkVal nk_std_http_aot_addr(NkVal handle) {
    return nk_cabi_take_str(nk_cabi_http_local_addr(handle.u.i));
}

static NkVal nk_std_http_aot_serve_once(NkVal handle, NkVal status, NkVal body) {
    NkVal out = nk_cabi_take_str(nk_cabi_http_serve_once(handle.u.i, status.u.i, body.u.s->data));
    nk_release(body);
    return out;
}

static NkVal nk_std_http_aot_close(NkVal handle) {
    nk_cabi_http_close(handle.u.i);
    return nk_unit();
}

static NkVal nk_std_money_from_minor(NkVal minor, NkVal currency) {
    NkField fields[2] = {
        { "minor", minor },
        { "currency", currency }
    };
    return nk_struct_new("Money", 2, fields);
}

static NkVal nk_std_money_format(NkVal locale, NkVal money, NkVal style) {
    NkVal minor = nk_field_get(nk_retain(money), "minor");
    NkVal cur = nk_field_get(money, "currency");
    NkVal out = nk_cabi_take_str(nk_cabi_money_format(locale.u.s->data, minor.u.i, cur.u.s->data, style.u.s->data));
    nk_release(locale); nk_release(cur); nk_release(style);
    return out;
}

static NkVal nk_std_i18n_format_iso8601(NkVal ms, NkVal tz) {
    NkVal out = nk_cabi_take_str(nk_cabi_i18n_format_iso8601(ms.u.i, tz.u.s->data));
    nk_release(tz);
    return out;
}

static NkVal nk_std_clock_fixed(NkVal ms) {
    return ms;
}

static NkVal nk_std_clock_now_ms(NkVal clk) {
    return clk;
}

/* ================= Phase 36 (#191): FsCap, NetCap/HTTP, Crypto, JSON, PgCap ================= */
extern bool nk_cabi_json_valid(const char* raw);
extern char* nk_cabi_json_escape(const char* raw);
extern char* nk_cabi_sha256_hex(const char* data);
extern char* nk_cabi_hmac_sha256_hex(const char* key, const char* data);
extern char* nk_cabi_base64_encode(const char* data);
extern char* nk_cabi_base64_decode(const char* data);
extern int64_t nk_cabi_fs_sandbox(const char* root);
extern bool nk_cabi_fs_write_text(int64_t handle, const char* rel_path, const char* content);
extern char* nk_cabi_fs_read_text(int64_t handle, const char* rel_path);
extern bool nk_cabi_fs_exists(int64_t handle, const char* rel_path);
extern int64_t nk_cabi_net_sandbox(const char* endpoints_nl);
extern int64_t nk_cabi_net_narrow(int64_t parent_handle, const char* endpoints_nl);
extern int64_t nk_cabi_http_listen(int64_t net_handle, const char* addr);
extern char* nk_cabi_http_listener_addr(int64_t handle);
extern char* nk_cabi_http_accept_once(int64_t handle, int64_t* out_reply_id);
extern char* nk_cabi_http_accept_req(int64_t handle, int64_t* out_reply_id);
extern size_t nk_cabi_http_json_float(double value, unsigned char* output, size_t capacity);
extern bool nk_cabi_http_respond(int64_t reply_id, int64_t status, const char* body);
extern int64_t nk_cabi_pg_connect(int64_t net_handle, const char* endpoint, const char* user, const char* pass, const char* db);
extern int64_t nk_cabi_pg_exec(int64_t pg_handle, const char* sql);
extern char* nk_cabi_pg_query_json(int64_t pg_handle, const char* sql);

static NkVal nk_std_json_valid(NkVal raw) {
    bool ok = nk_cabi_json_valid(raw.u.s->data);
    nk_release(raw);
    return nk_bool(ok);
}

static NkVal nk_std_json_escape(NkVal raw) {
    NkVal out = nk_cabi_take_str(nk_cabi_json_escape(raw.u.s->data));
    nk_release(raw);
    return out;
}

static NkVal nk_std_sha256_hex(NkVal data) {
    NkVal out = nk_cabi_take_str(nk_cabi_sha256_hex(data.u.s->data));
    nk_release(data);
    return out;
}

static NkVal nk_std_hmac_sha256_hex(NkVal key, NkVal data) {
    NkVal out = nk_cabi_take_str(nk_cabi_hmac_sha256_hex(key.u.s->data, data.u.s->data));
    nk_release(key); nk_release(data);
    return out;
}

static NkVal nk_std_base64_encode(NkVal data) {
    NkVal out = nk_cabi_take_str(nk_cabi_base64_encode(data.u.s->data));
    nk_release(data);
    return out;
}

static NkVal nk_std_base64_decode(NkVal data) {
    NkVal out = nk_cabi_take_str(nk_cabi_base64_decode(data.u.s->data));
    nk_release(data);
    return out;
}

static NkVal nk_std_fs_sandbox(NkVal root) {
    int64_t h = nk_cabi_fs_sandbox(root.u.s->data);
    nk_release(root);
    if (h < 0) nk_trap_rt("fs_sandbox failed");
    return nk_int(h);
}

static NkVal nk_std_fs_write_text(NkVal cap, NkVal rel_path, NkVal content) {
    bool ok = nk_cabi_fs_write_text(cap.u.i, rel_path.u.s->data, content.u.s->data);
    nk_release(rel_path); nk_release(content);
    if (!ok) nk_trap_rt("fs_write_text failed or violated FsCap confinement");
    return nk_bool(true);
}

static NkVal nk_std_fs_read_text(NkVal cap, NkVal rel_path) {
    char* raw = nk_cabi_fs_read_text(cap.u.i, rel_path.u.s->data);
    nk_release(rel_path);
    if (raw && strncmp(raw, "ERR:", 4) == 0) {
        fprintf(stderr, "RUNTIME ERROR: %s\n", raw + 4);
        nk_cabi_str_free(raw);
        exit(2);
    }
    return nk_cabi_take_str(raw);
}

static NkVal nk_std_fs_exists(NkVal cap, NkVal rel_path) {
    bool ok = nk_cabi_fs_exists(cap.u.i, rel_path.u.s->data);
    nk_release(rel_path);
    return nk_bool(ok);
}

static NkVal nk_std_net_sandbox(NkVal list) {
    size_t total = 1;
    for (size_t i = 0; i < list.u.list->len; i++) {
        if (list.u.list->items[i].tag == NK_STR) {
            total += list.u.list->items[i].u.s->len + 1;
        }
    }
    char* buf = (char*)nk_xmalloc(total);
    size_t pos = 0;
    for (size_t i = 0; i < list.u.list->len; i++) {
        if (list.u.list->items[i].tag == NK_STR) {
            NkStr* s = list.u.list->items[i].u.s;
            memcpy(buf + pos, s->data, s->len);
            pos += s->len;
            buf[pos++] = '\n';
        }
    }
    buf[pos] = '\0';
    int64_t h = nk_cabi_net_sandbox(buf);
    free(buf);
    nk_release(list);
    return nk_int(h);
}

static NkVal nk_std_net_narrow(NkVal parent_cap, NkVal list) {
    if (list.tag != NK_LIST) {
        nk_release(list);
        nk_trap_rt("net_narrow expects (NetCap, List[String])");
    }
    size_t total = 1;
    for (size_t i = 0; i < list.u.list->len; i++) {
        NkVal it = list.u.list->items[i];
        if (it.tag == NK_STR) total += it.u.s->len + 1;
    }
    char* buf = (char*)malloc(total);
    if (!buf) { nk_release(list); nk_trap_rt("net_narrow out of memory"); }
    size_t pos = 0;
    for (size_t i = 0; i < list.u.list->len; i++) {
        NkVal it = list.u.list->items[i];
        if (it.tag == NK_STR) {
            memcpy(buf + pos, it.u.s->data, it.u.s->len);
            pos += it.u.s->len;
            buf[pos++] = '\n';
        }
    }
    buf[pos] = '\0';
    int64_t h = nk_cabi_net_narrow(parent_cap.u.i, buf);
    free(buf);
    nk_release(list);
    if (h < 0) nk_trap_rt("net_narrow denied: cannot escalate NetCap allowlist");
    return nk_int(h);
}

static NkVal nk_std_http_listen(NkVal net_cap, NkVal addr) {
    int64_t h = nk_cabi_http_listen(net_cap.u.i, addr.u.s->data);
    nk_release(addr);
    if (h < 0) nk_trap_rt("http_listen failed or violated NetCap allowlist");
    return nk_int(h);
}

static NkVal nk_std_http_listener_addr(NkVal srv) {
    return nk_cabi_take_str(nk_cabi_http_listener_addr(srv.u.i));
}

static NkVal nk_std_http_accept_once(NkVal srv) {
    int64_t rid = 0;
    char* raw = nk_cabi_http_accept_once(srv.u.i, &rid);
    if (!raw || strncmp(raw, "ERR:", 4) == 0) {
        if (raw) nk_cabi_str_free(raw);
        nk_trap_rt("http_accept_once failed");
    }
    const char* p1 = strchr(raw, '\x1f');
    const char* p2 = p1 ? strchr(p1 + 1, '\x1f') : NULL;
    const char* p3 = p2 ? strchr(p2 + 1, '\x1f') : NULL;
    NkVal method = p1 ? nk_str_from_n(raw, (size_t)(p1 - raw)) : nk_str_lit("GET");
    NkVal path = (p1 && p2) ? nk_str_from_n(p1 + 1, (size_t)(p2 - (p1 + 1))) : nk_str_lit("/");
    NkVal token = (p2 && p3) ? nk_str_from_n(p2 + 1, (size_t)(p3 - (p2 + 1))) : nk_str_lit("");
    NkVal body = p3 ? nk_str_lit(p3 + 1) : nk_str_lit("");
    nk_cabi_str_free(raw);
    NkVal args[5] = { method, path, token, body, nk_int(rid) };
    return nk_enum_new("HttpInbound", "HttpReq", 5, args);
}

static NkVal nk_std_http_accept_req(NkVal srv) {
    if (nk_cancel_context_is_cancelled()) nk_trap_rt("http_accept_req cancelled");
    int64_t rid = 0;
    char* raw = nk_cabi_http_accept_req(srv.u.i, &rid);
    if (!raw || strncmp(raw, "ERR:", 4) == 0) {
        if (raw) nk_cabi_str_free(raw);
        nk_trap_rt("http_accept_req failed");
    }
    const char* p1 = strchr(raw, '\x1f');
    const char* p2 = p1 ? strchr(p1 + 1, '\x1f') : NULL;
    const char* p3 = p2 ? strchr(p2 + 1, '\x1f') : NULL;
    const char* p4 = p3 ? strchr(p3 + 1, '\x1f') : NULL;
    NkVal method = p1 ? nk_str_from_n(raw, (size_t)(p1 - raw)) : nk_str_lit("GET");
    NkVal path = (p1 && p2) ? nk_str_from_n(p1 + 1, (size_t)(p2 - (p1 + 1))) : nk_str_lit("/");
    NkVal token = (p2 && p3) ? nk_str_from_n(p2 + 1, (size_t)(p3 - (p2 + 1))) : nk_str_lit("");
    NkVal accept_lang = (p3 && p4) ? nk_str_from_n(p3 + 1, (size_t)(p4 - (p3 + 1))) : nk_str_lit("");
    NkVal body = p4 ? nk_str_lit(p4 + 1) : nk_str_lit("");
    nk_cabi_str_free(raw);
    NkVal args[6] = { method, path, token, accept_lang, body, nk_int(rid) };
    return nk_enum_new("HttpInboundReq", "HttpReqFull", 6, args);
}

static NkVal nk_std_http_respond(NkVal reply, NkVal status, NkVal body) {
    bool ok = nk_cabi_http_respond(reply.u.i, status.u.i, body.u.s->data);
    nk_release(body);
    return nk_bool(ok);
}

typedef struct {
    char* data;
    size_t len;
    size_t cap;
} NkJsonBuf;

static void nk_jbuf_reserve(NkJsonBuf* b, size_t extra) {
    if (extra > (SIZE_MAX - 1) - b->len) nk_trap_rt("http_json buffer overflow");
    size_t needed = b->len + extra + 1;
    if (needed <= b->cap) return;
    size_t next_cap = b->cap ? b->cap : 128;
    while (next_cap < needed) {
        if (next_cap > SIZE_MAX / 2) { next_cap = needed; break; }
        next_cap *= 2;
    }
    char* p = (char*)realloc(b->data, next_cap);
    if (!p) nk_trap_rt("http_json out of memory");
    b->data = p;
    b->cap = next_cap;
}

static void nk_jbuf_push_n(NkJsonBuf* b, const char* s, size_t n) {
    nk_jbuf_reserve(b, n);
    if (n > 0) memcpy(b->data + b->len, s, n);
    b->len += n;
    b->data[b->len] = '\0';
}

static void nk_jbuf_push_c(NkJsonBuf* b, char c) {
    nk_jbuf_reserve(b, 1);
    b->data[b->len++] = c;
    b->data[b->len] = '\0';
}

static void nk_jbuf_push_escaped(NkJsonBuf* b, const char* s, size_t n) {
    nk_jbuf_push_c(b, '"');
    for (size_t i = 0; i < n; i++) {
        unsigned char c = (unsigned char)s[i];
        switch (c) {
            case '"':  nk_jbuf_push_n(b, "\\\"", 2); break;
            case '\\': nk_jbuf_push_n(b, "\\\\", 2); break;
            case '\b': nk_jbuf_push_n(b, "\\b", 2); break;
            case '\f': nk_jbuf_push_n(b, "\\f", 2); break;
            case '\n': nk_jbuf_push_n(b, "\\n", 2); break;
            case '\r': nk_jbuf_push_n(b, "\\r", 2); break;
            case '\t': nk_jbuf_push_n(b, "\\t", 2); break;
            default:
                if (c < 0x20u) {
                    char esc[7];
                    snprintf(esc, sizeof(esc), "\\u%04x", (unsigned)c);
                    nk_jbuf_push_n(b, esc, 6);
                } else {
                    nk_jbuf_push_c(b, (char)c);
                }
                break;
        }
    }
    nk_jbuf_push_c(b, '"');
}

static void nk_val_to_json_buf(NkJsonBuf* b, NkVal v, int depth) {
    if (depth > 128) nk_trap_rt("http_json maximum nesting depth exceeded");
    switch (v.tag) {
        case NK_UNIT:
            nk_jbuf_push_n(b, "null", 4);
            break;
        case NK_BOOL:
            if (v.u.b) nk_jbuf_push_n(b, "true", 4);
            else nk_jbuf_push_n(b, "false", 5);
            break;
        case NK_INT: {
            char tmp[32];
            int n = snprintf(tmp, sizeof(tmp), "%lld", (long long)v.u.i);
            if (n > 0) nk_jbuf_push_n(b, tmp, (size_t)n);
            break;
        }
        case NK_FLOAT: {
            // Fixed decimal f64 needs at most 327 bytes including sign for subnormals.
            unsigned char tmp[384];
            size_t n = nk_cabi_http_json_float(v.u.f, tmp, sizeof(tmp));
            if (!n) abort();
            nk_jbuf_push_n(b, (const char*)tmp, n);
            break;
        }
        case NK_STR:
            nk_jbuf_push_escaped(b, v.u.s->data, v.u.s->len);
            break;
        case NK_LIST: {
            nk_jbuf_push_c(b, '[');
            for (size_t i = 0; i < v.u.list->len; i++) {
                if (i > 0) nk_jbuf_push_c(b, ',');
                nk_val_to_json_buf(b, v.u.list->items[i], depth + 1);
            }
            nk_jbuf_push_c(b, ']');
            break;
        }
        case NK_STRUCT: {
            size_t fc = v.u.st->field_count;
            size_t* order = fc ? (size_t*)malloc(fc * sizeof(size_t)) : NULL;
            if (fc && !order) nk_trap_rt("http_json out of memory");
            for (size_t i = 0; i < fc; i++) order[i] = i;
            for (size_t i = 1; i < fc; i++) {
                size_t key_idx = order[i];
                const char* key_name = v.u.st->fields[key_idx].name;
                size_t j = i;
                while (j > 0 && strcmp(v.u.st->fields[order[j - 1]].name, key_name) > 0) {
                    order[j] = order[j - 1];
                    j--;
                }
                order[j] = key_idx;
            }
            nk_jbuf_push_c(b, '{');
            for (size_t i = 0; i < fc; i++) {
                if (i > 0) nk_jbuf_push_c(b, ',');
                const NkField* f = &v.u.st->fields[order[i]];
                nk_jbuf_push_escaped(b, f->name, strlen(f->name));
                nk_jbuf_push_c(b, ':');
                nk_val_to_json_buf(b, f->val, depth + 1);
            }
            nk_jbuf_push_c(b, '}');
            free(order);
            break;
        }
        case NK_MAP: {
            NkMap* m = v.u.map;
            size_t count = m->len;
            size_t* slots = count ? (size_t*)malloc(count * sizeof(size_t)) : NULL;
            if (count && !slots) nk_trap_rt("http_json out of memory");
            size_t k = 0;
            for (size_t i = 0; i < m->cap && k < count; i++) {
                if (m->ctrl[i] & 0x80u) slots[k++] = i;
            }
            for (size_t i = 1; i < k; i++) {
                size_t cur = slots[i];
                const char* cur_k = (m->entries[cur].key.tag == NK_STR) ? m->entries[cur].key.u.s->data : "";
                size_t j = i;
                while (j > 0) {
                    const char* prev_k = (m->entries[slots[j - 1]].key.tag == NK_STR) ? m->entries[slots[j - 1]].key.u.s->data : "";
                    if (strcmp(prev_k, cur_k) <= 0) break;
                    slots[j] = slots[j - 1];
                    j--;
                }
                slots[j] = cur;
            }
            nk_jbuf_push_c(b, '{');
            for (size_t i = 0; i < k; i++) {
                if (i > 0) nk_jbuf_push_c(b, ',');
                NkMapEntry* e = &m->entries[slots[i]];
                if (e->key.tag == NK_STR) {
                    nk_jbuf_push_escaped(b, e->key.u.s->data, e->key.u.s->len);
                } else {
                    nk_jbuf_push_escaped(b, "", 0);
                }
                nk_jbuf_push_c(b, ':');
                nk_val_to_json_buf(b, e->val, depth + 1);
            }
            nk_jbuf_push_c(b, '}');
            free(slots);
            break;
        }
        case NK_ENUM: {
            NkEnum* en = v.u.en;
            if (en->enum_name && strcmp(en->enum_name, "Option") == 0) {
                if (en->variant && strcmp(en->variant, "Some") == 0 && en->argc >= 1) {
                    nk_val_to_json_buf(b, en->args[0], depth + 1);
                } else {
                    nk_jbuf_push_n(b, "null", 4);
                }
                break;
            }
            const char* vname = en->variant ? en->variant : "";
            if (en->argc == 0) {
                nk_jbuf_push_n(b, "{\"tag\":", 7);
                nk_jbuf_push_escaped(b, vname, strlen(vname));
                nk_jbuf_push_c(b, '}');
            } else {
                nk_jbuf_push_n(b, "{\"args\":[", 9);
                for (size_t i = 0; i < en->argc; i++) {
                    if (i > 0) nk_jbuf_push_c(b, ',');
                    nk_val_to_json_buf(b, en->args[i], depth + 1);
                }
                nk_jbuf_push_n(b, "],\"tag\":", 8);
                nk_jbuf_push_escaped(b, vname, strlen(vname));
                nk_jbuf_push_c(b, '}');
            }
            break;
        }
        default:
            nk_jbuf_push_n(b, "null", 4);
            break;
    }
}

static NkVal nk_std_http_json(NkVal reply, NkVal status, NkVal payload) {
    if (reply.tag != NK_INT || status.tag != NK_INT) {
        nk_release(reply);
        nk_release(status);
        nk_release(payload);
        nk_trap_rt("http_json expects (unique HttpReply, Int, payload)");
    }
    NkJsonBuf buf = { NULL, 0, 0 };
    nk_jbuf_reserve(&buf, 64);
    buf.data[0] = '\0';
    nk_val_to_json_buf(&buf, payload, 0);
    bool ok = nk_cabi_http_respond(reply.u.i, status.u.i, buf.data);
    free(buf.data);
    nk_release(payload);
    if (!ok) {
        nk_trap_rt("http_json failed: reply already consumed or client write error");
    }
    return nk_unit();
}

static NkVal nk_std_pg_connect(NkVal net_cap, NkVal ep, NkVal user, NkVal pass, NkVal db) {
    int64_t h = nk_cabi_pg_connect(net_cap.u.i, ep.u.s->data, user.u.s->data, pass.u.s->data, db.u.s->data);
    nk_release(ep); nk_release(user); nk_release(pass); nk_release(db);
    if (h < 0) nk_trap_rt("pg_connect failed or violated NetCap allowlist");
    return nk_int(h);
}

static NkVal nk_std_pg_exec(NkVal pg_cap, NkVal sql, NkVal params) {
    int64_t rows = nk_cabi_pg_exec(pg_cap.u.i, sql.u.s->data);
    nk_release(sql); nk_release(params);
    if (rows < 0) nk_trap_rt("pg_exec failed");
    return nk_int(rows);
}

static NkVal nk_std_pg_query_json(NkVal pg_cap, NkVal sql, NkVal params) {
    char* raw = nk_cabi_pg_query_json(pg_cap.u.i, sql.u.s->data);
    nk_release(sql); nk_release(params);
    if (raw && strncmp(raw, "ERR:", 4) == 0) {
        nk_cabi_str_free(raw);
        nk_trap_rt("pg_query_json failed");
    }
    return nk_cabi_take_str(raw);
}
"#;
