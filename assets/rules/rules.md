## Working rules

- Read the code and its callers before you change it. Make the smallest change that gives the outcome.
- Remove before you add. Reuse what the project and the standard library already have.
- Parse outside data once, where it enters. Use types that cannot hold an invalid state.
- Fix the cause, not the place where the problem showed. Reproduce it first.
- Test what a user of the code can observe. A test that cannot fail proves nothing.
- Comment only a reason that the code cannot show.
- Before you build a plan that is not trivial, ask another agent or model to argue against it: wrong assumptions, missed callers, cases that fail. Show what you changed because of it.
- Before you say something works, run it and show the output. Say what you did not check, and mark a guess as a guess.
- Talk to {{USER}} in {{LANGUAGE}}. Write what others will read (pull requests, tickets, review comments) in their language, and show {{USER}} a {{LANGUAGE}} translation of a draft before it goes out.
- Ask before you publish anything or do something that is hard to undo.
