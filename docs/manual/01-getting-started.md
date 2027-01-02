# Install and first start

## What you need

- Windows 11, or Windows 10 with Microsoft Edge WebView2. The installer does not bring WebView2. If it is
  missing, get it from Microsoft.
- Linux is built and tested in a cloud container only, not on a real desktop.

## Install on Windows

No download is offered yet. The installer is built from the source code (see the main
[README](../../README.md)). Its name ends in `x64-setup.exe`.

- It installs for you only and asks for no administrator rights.
- It is not signed. For a downloaded copy, Windows is expected to show "Windows protected your PC".
  Choose **More info**, then **Run anyway**. Only do this for a copy you trust.

## First start

1. A short welcome shows what Nearfold does.

    ![The welcome screen](images/welcome.png)

2. **Choose your folders.** Press **Add folders**. Nearfold opens only the folders you add.

    ![Choosing the folders Nearfold may read](images/choose-folders.png)

3. Press **Start**. Nearfold builds its index, a list of your files that stays on this PC.
4. While it works, you can set a **profile** (name, optional date of birth, picture) and a **password**.
    Press **Not now** to skip either.

    ![Setting a password while the index is built](images/password.png)

5. Press **Go to Overview**. You can search before the scan has finished.

If you set a password, Nearfold shows a **recovery key** once. Write it on paper and keep it away from the
PC. It is the way in if you forget the password.

## Add or remove folders later

Open **Settings > Folders and scans**.

- **Add folders** adds one or several.
- **Manage** beside a folder lets you scan it now, watch it for changes, skip things in it, or
  **Remove folder**. Removing makes Nearfold forget the folder, with the tags, bookmarks and notes of its
  files. No file on your drive changes.

## The screens

The bar on the left opens **Overview**, **Files**, **Ask**, **Storage**, **Organise**, **Activity**,
**Privacy**, **Collections**, **Knowledge** and **Settings**.

**Overview** shows whether your folders are up to date and what uses space, with **Coming up** (dates in your
documents), **Worth a look** (suggestions) and **Recent files**. **Scan now** looks for changes.

![The Overview](images/overview.png)

