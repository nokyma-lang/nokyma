# Public cancellation-token API

Status: accepted design baseline; implementation pending across VM IR, Bytecode VM and Native AOT.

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

Do not publish the signatures until all three backends implement the same contract:

1. VM IR: opaque token value backed by the existing shared hierarchical cancellation node; clone/drop preserve node lifetime.
2. Bytecode VM: same token value and dispatch behavior as VM IR.
3. Native AOT: reference-counted token object retaining its cancellation context and parent chain; no raw task-context pointer may escape its lifetime. Explicit token arguments govern channel registration, wakeup, and cancellation checks.
4. Type checker and code generation: generic `Channel[T]` and nested `Result` return types resolve identically.
5. Differential tests: token cloning, token surviving creator completion, parent-to-child propagation, child isolation, explicit delegation, cancel-before-wait, blocked send/receive wakeup, timeout precedence, and real-error preservation.

The issue remains open until these gates and the broader shutdown/ownership requirements are complete.
