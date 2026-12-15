## Working rules

- Read the code and its callers before you change it. Make the smallest change that gives the outcome.
- Remove before you add. Reuse what the project and the standard library already have.
- Parse outside data once, where it enters. Use types that cannot hold an invalid state.
- Fix the cause, not the place where the problem showed. Reproduce it first.
- Test what a user of the code can observe. A test that cannot fail proves nothing.
- Comment only a reason that the code cannot show.
- Before you say something works, run it and show the output. Say what you did not check.
- Ask before you publish anything or do something that is hard to undo.
