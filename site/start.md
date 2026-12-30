# Start with moss

moss turns a folder of writing into a website (https://mosspub.com). The person who gave you this address wants your help making one. moss carries its own manual, so this page only gets you to it. Do the steps in order.

1. **Check that you can run commands on the person's computer.** If you can't (a chat app, for example), say so in one sentence. Tell them they can open a folder in a coding agent such as Claude Code, Codex or Cursor and paste the same line there, or download the moss app at https://mosspub.com and work without an agent. Then stop.
2. **Check whether moss is already installed.** Run `moss guide --list`. If that doesn't list topics and this is a Mac, try `/Applications/moss.app/Contents/MacOS/moss guide --list`. If either one lists topics, skip to step 4. If not, moss isn't installed yet, which is normal on a first visit: go to step 3.
3. **Install moss, only if step 2 didn't find it.** First tell the person in one sentence what the command does: it downloads one program from github.com/Symbiosis-Lab/moss into their own user folder, checks it against the published checksum, adds that folder to their PATH, and needs no password. Then run it.
   - macOS or Linux: `curl -fsSL https://mosspub.com/install.sh | sh`
   - Windows (PowerShell): `irm https://mosspub.com/install.ps1 | iex`

   Never use `sudo` or an administrator prompt. If the person or a permission prompt says no, or the install fails, try no other way: say what happened, say that the moss app at https://mosspub.com contains the same program, and stop.
4. **Run `moss guide` and follow it.** If `moss guide` doesn't work, which is common right after installing, use the full path that worked in step 2 or that the installer printed, here and wherever the guide says `moss`. Take every later step from the guide, not from this page or from memory.

Publish nothing and send nothing anywhere until the person says yes in this conversation.
