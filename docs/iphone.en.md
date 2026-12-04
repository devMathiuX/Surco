# Install Surco on iPhone

*[Versión en español](iphone.md)*

Surco isn't on the App Store. You install it for free with **SideStore**, an app that signs other apps with your own Apple account. The first time you need a Windows computer; after that everything happens on the iPhone.

It takes about 20 minutes. Take it slowly and in order.

## What you need

- An **iPhone with iOS 17 or newer**, with a passcode.
- A **64-bit Windows 10 or 11 computer** (a Mac or Linux works too; the steps are similar).
- The iPhone's **USB cable**.
- An **Apple account** (Apple ID). A free one is enough; it can be the one on the iPhone or a different one.
- **Wi-Fi**. SideStore doesn't install or refresh apps over mobile data.

## Part 1: set up the computer

1. **Install iTunes from Apple's site**: [apple.com/itunes/download/win64](https://www.apple.com/itunes/download/win64). It brings the drivers Windows needs to see the iPhone. You don't need to open it or sign in.
   - iTunes from the Microsoft Store usually works too. If it doesn't, try the **Apple Devices** app from the Microsoft Store.
2. **Install iloader**, the program that puts SideStore on the iPhone: download [iloader-windows-x64.msi](https://github.com/nab138/iloader/releases/latest/download/iloader-windows-x64.msi), open it and follow the installer.

## Part 2: set up the iPhone

1. From the App Store, install **[LocalDevVPN](https://apps.apple.com/app/localdevvpn/id6755608044)** (free). SideStore uses it to install and refresh apps from the iPhone itself. It doesn't send your data anywhere: it's a local VPN.
2. Open it and tap **Connect**. If it asks to **Allow VPN Configurations**, tap **Allow** and enter your passcode.

## Part 3: install SideStore

1. Plug the iPhone into the computer. If the iPhone asks **Trust This Computer?**, tap **Trust** and enter your passcode.
2. Open **iloader** on the computer.
3. Sign in with your Apple account. Type the password exactly: it's case-sensitive.
4. Pick your iPhone from the list.
5. Click **Install SideStore (Stable)** and wait until it finishes.

You can unplug the cable now. You won't need the computer again (except in the cases under [If something goes wrong](#if-something-goes-wrong)).

## Part 4: allow SideStore on the iPhone

The iPhone won't open SideStore until you trust your own account and turn on Developer Mode.

1. Go to **Settings › General › VPN & Device Management**.
2. Under **Developer App**, tap your Apple account.
3. Tap **Trust "your account"** and confirm. (On iOS 18 or newer it says **Allow & Restart**: tap it and enter your passcode.)
4. Go to **Settings › Privacy & Security**, scroll to the bottom and turn on **Developer Mode**. The iPhone restarts.
5. When it's back on, it asks whether to turn on Developer Mode: tap **Turn On** and enter your passcode.

## Part 5: first launch of SideStore

1. Open **LocalDevVPN** and tap **Connect** (it must be connected every time SideStore installs or refreshes something).
2. Open **SideStore** and sign in with **the same Apple account** you used in iloader.
3. Go to the **My Apps** tab and tap the **7 DAYS** counter next to SideStore. This finishes the setup.
4. If it asks whether to revoke or create a new certificate, tap **Yes** or **Refresh Now**.

Don't install anything before this step: SideStore has to refresh itself first.

If signing in shows a **401** or **-45063** error, see [If something goes wrong](#error-401-or-adi-native-error--45063-when-signing-in).

## Part 6: install Surco

1. In SideStore, go to the **Sources** tab and tap **+**.
2. Paste this address and confirm:

   ```
   https://devmathiux.github.io/Surco/sidestore.json
   ```

3. Open the **Surco** source that just appeared and tap the install button next to **Surco** (it says **GET** or **FREE**, depending on your SideStore version).
4. Wait until it finishes. Surco shows up on your home screen like any other app.

Done. In Surco, go to **Library** and paste the link of a Spotify, YouTube or YouTube Music playlist to get started. If you already use Surco on your computer, sign in under **Settings › Account** with the same email and your playlists show up.

## Keeping it running

**Every 7 days.** With a free Apple account, apps installed this way last 7 days. SideStore refreshes them in the background as long as there's Wi-Fi and LocalDevVPN is connected. To be safe, open SideStore once a week, go to **My Apps** and tap **Refresh All**. If the 7 days run out, Surco won't open until you refresh it from SideStore: **your playlists and settings aren't lost**.

**Updates.** When a new version of Surco is out, SideStore shows it in **My Apps** with an **Update** button.

**App limit.** A free account allows **3 apps at a time** installed this way, SideStore included (so Surco plus one more). Apple also allows at most **10 different apps per week**; reinstalling the same app doesn't add up, but trying many different apps does.

## If something goes wrong

### Error 401 or "ADI native error -45063" when signing in

This is a known SideStore problem with the "anisette" server (the one that makes Apple think the sign-in comes from a computer). It's not your password. Fix it in SideStore's settings:

1. **Settings › User Customizations › On-Device Anisette**: turn it off.
2. **Settings › Anisette Servers**: pick another server and turn off **Enable Auto Rotation**. The one that worked for us is `https://mac-ani.jkcoxson.com` (listed as **jkcoxson**). You can also try **SideStore (new)**.
3. **Settings › User Customizations › Anisette Client Config**: scroll down, tap **Remote Server Sync** and save with **Save as Overrides**.
4. If it still fails, in that same place set **Client Info** to this and save:

   ```
   <MacBookPro13,3> <Mac OS X;26.6;25F84> <com.apple.AuthKit/1 (com.apple.akd/1.0)>
   ```

5. **Settings › User Customizations › Reset adi.pb**, choosing the option that **keeps the headers**.
6. Close SideStore completely (swipe it up in the app switcher), open it and sign in again.

If it still doesn't work, repeat the steps with another server from the list.

**Careful:** don't use **Reset to Defaults** (it erases everything you set up) and don't revoke certificates to fix this error: it's unrelated and you can lose your installed apps.

### "Could not connect" or errors when installing or refreshing

- Check that you're on **Wi-Fi** and **LocalDevVPN** says connected.
- Turn off any ad or DNS blocker (NextDNS, AdGuard, etc.) while SideStore works.
- Close and reopen SideStore and LocalDevVPN.
- If it still fails after updating or restoring the iPhone, the pairing file expired: plug the iPhone into the computer, open iloader and use **Manage Pairing File › Place in All Apps**.

### Surco won't open

The 7 days most likely ran out. Connect LocalDevVPN, open SideStore, go to **My Apps** and tap Surco's counter to refresh it. If SideStore won't open either, reinstall it with iloader from the computer (Part 3); your Surco data stays.

### "You cannot register more than 10 App IDs"

Apple limits different apps per week. Wait until one frees up (the counter is in **My Apps**) and try again.

## Other ways

The `Surco-<version>-ios.ipa` file is on every [release](https://github.com/devMathiuX/Surco/releases/latest). You can install it with AltStore, Sideloadly (from the computer, also with a free account) or Xcode. Sideloadly doesn't refresh by itself: every 7 days you have to reinstall from the computer.

SideStore's official guide, in case something changed: [docs.sidestore.io](https://docs.sidestore.io).
