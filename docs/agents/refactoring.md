The refactoring standard: one line per choice, its reason and the issue it came from. `check-it`'s refactoring reviewer reads it; `ask-it` adds a line only where the person keeps it.

- A duplicate a change introduces is folded into the existing code in the same change: a second copy drifts (#3, #5, #6).
- The block coder's inner loop indexes directly rather than through a helper, where the helper's cost is measured (#5).
