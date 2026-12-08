# Task (Refactor): Order Lifecycle State Machine

Refactor the fragile starter `apply_order_event(state, event)` into a clean, explicit transition function supporting:
- States: `"Draft"`, `"Confirmed"`, `"Paid"`, `"Shipped"`, `"Cancelled"`
- Valid transitions:
  - `"Draft"` + `"confirm"` -> `"OK:Confirmed"`
  - `"Draft"` + `"cancel"` -> `"OK:Cancelled"`
  - `"Confirmed"` + `"pay"` -> `"OK:Paid"`
  - `"Confirmed"` + `"cancel"` -> `"OK:Cancelled"`
  - `"Paid"` + `"ship"` -> `"OK:Shipped"`
- Any other state/event pair MUST return `"ERR:INVALID_TRANSITION:" + state + ":" + event`.
