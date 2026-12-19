# Start with moss

The person who gave you this address asked for what it says. moss is a program that turns a folder of writing into a website (https://mosspub.com). It carries its own manual, so this page only gets you to it. Do the steps in order.

1. If you cannot run commands on the person's computer (a chat app), say so in one sentence. Tell them they can open a folder in a coding agent such as Claude Code, Codex or Cursor and paste the same line, or download the moss app at https://mosspub.com and work without an agent. Stop.
2. Run `moss guide --list`. If it lists topics, go to step 4. Other programs are called `moss`; only this one has `guide`.
3. Install moss. First tell the person in one sentence what the command does: it downloads one program from github.com/Symbiosis-Lab/moss into their own user folder, checks it against the published checksum, adds that folder to their PATH, and needs no password.
   - macOS or Linux: `curl -fsSL https://mosspub.com/install.sh | sh`
   - Windows (PowerShell): `irm https://mosspub.com/install.ps1 | iex`

   If `moss guide` doesn't work afterwards, run moss by the full path the installer printed. Never use `sudo` or an administrator prompt. If the person says no, or the install fails, try no other way: say what failed, say that the moss app at https://mosspub.com contains the same program, and stop.
4. Run `moss guide` and follow it. It tells you what to look at in the folder, what to ask the person, and how to show them the site. Take every later step from it, not from this page or from memory.

Publish nothing and send nothing anywhere until the person says yes in this conversation.
