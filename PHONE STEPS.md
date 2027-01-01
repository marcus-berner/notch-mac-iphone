# The notch on your iPhone

The page comes from your own computer. Only your own Tailscale devices can open it. The computer must be on and awake.

Do part 1 on the computer. Do part 2 on the iPhone.

## Part 1, the computer

### Get Tailscale

1. Install Tailscale on the computer from https://tailscale.com/download
2. Sign in to Tailscale on the computer.
3. Install Tailscale on the iPhone from the App Store.
4. Sign in on the iPhone with the same account.
5. Open https://console.tailscale.com/admin/machines in a browser.
6. Make sure that the computer and the iPhone are both in the list.
7. Look at the name of the computer. The next part makes this name public.
8. Rename the computer there if the name is private.
9. Open https://console.tailscale.com/admin/dns in the browser.
10. Select Enable MagicDNS if it is off.
11. Find HTTPS Certificates on the same page.
12. Select Enable HTTPS.

### Start the helper

13. Open Terminal on a Mac, or PowerShell on Windows.
14. Type `cd` and a space, then drag the folder with `install.py` into the window.
15. Press Enter.
16. On a Mac, run `python3 install.py --phone`
17. On Windows, run `python install.py --phone`
18. Open http://127.0.0.1:8770 in a browser on the computer.
19. Make sure that you see your notch page.

### Let the phone in

20. On Windows, or on a Mac with the `tailscale` command, run `tailscale serve --bg --https=8443 8770`
21. On a Mac with the App Store app, run `/Applications/Tailscale.app/Contents/MacOS/Tailscale serve --bg --https=8443 8770`
22. Open the link if the command shows one, and approve HTTPS.
23. Run the command again if you had to approve.
24. Copy the address that starts with `https://` and ends with `:8443`.
25. Send this address to your iPhone.

This setting stays on after a restart. Do not use `tailscale funnel`. Funnel makes a page public.

## Part 2, the iPhone

1. Open the Tailscale app.
2. Make sure that it says Connected.
3. Open the address in Safari.
4. Make sure that the page says Live.
5. Tap the page menu button next to the address.
6. Tap Share. In some layouts, the Share button is already on the screen.
7. Scroll down and tap Add to Home Screen.
8. Tap Edit Actions at the bottom if you do not see it.
9. Turn on Open as Web App.
10. Tap Add.
11. Open the new icon on the Home Screen.

## If it does not work

1. The page does not open. Make sure that Tailscale is connected on both devices.
2. The page says not reachable. Wake the computer.
3. The computer page does not open. Ask Claude to read `helper.log` of the phone page.
4. The lists are empty. Run step 16 or step 17 again.
5. You added a Claude account. Run `install.py --settings` on a Mac first, then step 16 or step 17 again.
6. A Mac asks to let Python read a folder or the clipboard. Select Allow.

## How to undo

1. Hold the icon on the iPhone, then tap Remove App, then Delete from Home Screen.
2. On the computer, run `tailscale serve --https=8443 off`
3. On a Mac with the App Store app, use the long command from step 21 for this too.
4. On a Mac, run `launchctl bootout gui/$(id -u)/com.notch.phone`
5. On a Mac, move `com.notch.phone.plist` out of `~/Library/LaunchAgents`.
6. On Windows, run `Unregister-ScheduledTask "Notch phone helper"` in PowerShell.
7. On the Tailscale DNS page, select Disable HTTPS if nothing else uses it.

Your notes stay as they are.
