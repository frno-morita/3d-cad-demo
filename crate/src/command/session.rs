//! Modal command state machine (`Idle | AwaitingPoint | AwaitingNumber | ...`)
//! driven by `CommandEvent` and emitting `PromptState`. Owned by task `1.1`.
