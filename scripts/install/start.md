# Start with moss

The person who sent you here asked for this. moss turns a folder of Markdown into a website (https://mosspub.com). Do these steps in order.

1. If you cannot run commands on this computer (a chat app), tell the person so in one sentence and send them to https://mosspub.com/docs/ to download the moss app. Stop here.
2. Run `moss guide --list`. If it lists topics, moss is installed: go to step 4. Other programs are also called `moss`; only this one has `moss guide`.
3. Install moss for this user. It needs no sudo or administrator:
   - macOS or Linux: `curl -fsSL https://mosspub.com/install.sh | sh`
   - Windows (PowerShell): `irm https://mosspub.com/install.ps1 | iex`

   If `moss` is not found afterwards, run it by the full path the installer printed.
4. In the person's folder (make an empty one if they have none), run `moss agents init`, so the next session finds moss without this page.
5. Run `moss guide` and follow it. It opens with "What are you doing?" and sends you to the topic for the task.
