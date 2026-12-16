# Public cancellation-token API

Status: accepted design; implementation candidate is present on PR #132. Merge remains gated on cross-backend CI and regression review.

## Surface

```nk
let token = current_cancel_token()
let cancelled = is_cancelled(token)
cancel_token(token)

let sent: Result[ChannelSendOutcome, String] =
    send_cancelable(channel, value, token)
let received: Result[ChannelRecvOutcome[T], String] =
    recv_cancelable(channel, token)
let received_or_timeout: Result[ChannelRecvOutcome[T], String] =
    recv_timeout_cancelable(channel, timeout_ms, token)
```

Signatures:

- `current_cancel_token() -> CancellationToken`
- `is_cancelled(CancellationToken) -> Bool`
- `cancel_token(CancellationToken) -> Unit`
- `send_cancelable(Channel[T], T, CancellationToken) -> Result[ChannelSendOutcome, String]`
- `recv_cancelable(Channel[T], CancellationToken) -> Result[ChannelRecvOutcome[T], String]`
- `recv_timeout_cancelable(Channel[T], Int, CancellationToken) -> Result[ChannelRecvOutcome[T], String]`

The token parameter is explicit and last in each cancelable channel operation. Public dispatch must not silently substitute the caller's TLS token.

## Token identity, authority and lifetime

- A token is an opaque, cloneable handle to one cancellation context. Clones share the same identity and monotonic state.
- `current_cancel_token()` returns a handle to the current task's context. A spawned child still receives its own child context through structured task inheritance.
- A child never receives its parent's token implicitly. Passing a token explicitly to another task delegates the authority represented by that token; callers should pass only the scope they intend to control.
- `cancel_token(token)` marks that context and its descendants cancelled. It never walks upward or sideways to a parent or sibling.
- A token may outlive the task that created it. The runtime node must therefore have independent shared ownership; it must not be a borrowed pointer to TLS, a task stack frame, or task storage freed at task completion.
- A completed context remains a valid, inert token target while handles exist. Cancelling it is safe and idempotent; it does not resurrect completed tasks.
- The language cannot construct a token from an integer, pointer, or user-defined struct.

## Outcomes and precedence

- Real runtime failures are `Result::Err(String)`; they are not represented as cancellation.
- Send returns `Sent` only after enqueue; cancellation before enqueue returns `Cancelled` and the consumed value is released exactly once.
- Receive returns `Received(value)` only after dequeue; cancellation before dequeue leaves the queue unchanged.
- Timed receive distinguishes `TimedOut` from `Cancelled`. The deadline starts when the operation is invoked.
- Under the channel mutex, successful enqueue/dequeue wins only if its ownership transfer has already occurred. Cancellation observed before that transfer wins. Existing non-cancelable channel primitives retain their current behavior.
- Cancellation is cooperative. It wakes registered channel waiters and is observed at runtime checkpoints; it does not forcibly interrupt native code or drivers.

## Backend parity gates

Before merging the public signatures, CI must demonstrate the same contract across all three backends:

1. VM IR and Bytecode VM share the opaque cloneable handle backed by the hierarchical cancellation node.
2. Native AOT uses a reference-counted token value; task contexts retain their parent, and exported tokens retain their own context beyond task completion. Explicit tokens govern waiter registration, wakeup and cancellation checks.
3. The type checker resolves `Channel[T]` and nested `Result` outcomes through polymorphic builtin checks.
4. Regression coverage includes creator-task completion, child isolation, explicit delegation to an unrelated waiter task, blocked waiter wakeup, ordinary send/receive, timeout, and the existing cancel-before-wait and ownership tests.
5. CI must pass on both architectures, including compiler, AOT, sanitizers, PetShop and existing channel cancellation suites. No backend parity is considered proven until the exact PR head SHA is green.

The issue remains open until these gates and the broader shutdown/ownership requirements are complete.
