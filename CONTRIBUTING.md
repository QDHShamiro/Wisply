# Contributing

Thanks for helping. Bug reports, measurements from your own computer and small fixes are the most useful things you
can send.

## Report a bug

Open an issue with the bug form. Paste the output of `wisply doctor` and say which system, browser and AI app you use.
Leave out anything private: tokens, cookies, mails, chats, names of your files or tabs.

Security problems go through GitHub's private report instead: [SECURITY.md](SECURITY.md).

## Send numbers

`wisply bench`, `wisply bench --real` and `wisply bench stack --md` print tables you can paste into an issue or a
discussion. Numbers from other computers, systems and tool versions are welcome, also where Wisply comes out worse.

## Change the code

1. Fork, then branch off `main` (`fix/...`, `feat/...`, `docs/...`).
2. Read [HOW-TO-SETUP.md](HOW-TO-SETUP.md) first. It is the runbook: layout, traps and how to check a change.
3. Build and check:

   ```
   cargo build --release -p wisply -p wisply-ui
   cargo fmt --all --check
   cargo clippy --workspace --all-targets --locked -- -D warnings
   cargo test --workspace
   wisply selftest
   ```

4. Open a pull request: what changed and why, and how you checked it.

## House rules

- No code comments. What a reader needs to know goes into `HOW-TO-SETUP.md`.
- Output is plain text, one line per action, no JSON, no emoji.
- Secrets never show up in logs or output.
- Every number in the README is measured and can be measured again (`wisply bench`, `wisply bench stack`,
  `wisply selftest`).
- A feature works for every AI app Wisply supports, not only for one.

By sending a pull request you agree that your change is published under the [Apache 2.0 license](LICENSE).
