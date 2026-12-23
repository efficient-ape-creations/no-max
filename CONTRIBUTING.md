# Contributing

Thanks for helping improve NO-Max. Issues and pull requests are
welcome.

## Before you open a pull request

- Run `cargo xtask check` and make sure it ends with `0 FAIL`. The same
  check runs on GitHub for every pull request.
- Keep the template a template: the three blank plugins (effect,
  instrument, MIDI) stay minimal. Improvements to tooling, tests, docs,
  safety and structure are what this repo is for. A finished plugin
  belongs in its own repo made from the template.
- If you change one kind, check the others still rename cleanly:
  `cargo xtask rename "Test" --kind <kind>` in a throwaway copy, then
  `cargo xtask check` there.
- If you change how the project is organised or how to work in it, update
  `CLAUDE.md` in the same pull request. Agents read it; it must stay true.
- Don't add dependencies without explaining why in the pull request. Any
  new crate must build with the pinned Rust version, have a
  GPLv3-compatible licence, and be listed in `THIRD_PARTY.md`.

## AI-assisted contributions

Welcome. This template was itself made with AI help. Please make sure you
have run the check, read the diff, and can explain the change.

## Licence

By contributing, you agree that your contribution is licensed under the
GNU General Public License v3.0 or later, like the rest of the project.
