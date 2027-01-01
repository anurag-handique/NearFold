# Lock, vault and privacy

## What stays on your PC

Your files, names and contents are never sent anywhere. The network is used only when you press
**Download** for a model, or **Check now** for a new version (you can also switch on a check at each start).

The index is in `%LOCALAPPDATA%\io.github.anurag-handique.nearfold` on Windows. **It is not encrypted.**
Anyone who can use your Windows account can read it. The **Privacy** screen shows what is stored.

![The Privacy screen](images/privacy.png)


## App lock (optional)

**Settings > Profile and lock > Set a password…** makes Nearfold ask for it at each start and after a time
without use. The password needs at least 8 characters. You can also use **Windows Hello** where the PC has
it.

**The app lock only keeps people out of the Nearfold window. It does not encrypt the index or your files.**

## Vault (optional)

The vault is a folder with **encrypted copies** of files you choose. The encryption **has not been reviewed
by anyone outside the project.** Use copies of files you can afford to lose until you trust it.

1. **Privacy > Make a vault…**. The password needs at least 12 characters.

    ![Making a vault](images/make-vault.png)

2. Write down the recovery key and type two parts of it back. **If you lose both password and recovery key,
    the files are gone.** Nobody can reset them.
3. Add a file with **Put in the vault…** in its details.
4. Nearfold then asks whether to delete the original. **Delete the original** removes it for good, not to
    the Recycle Bin. **Keep the original** is the safe choice. Other copies may exist in backups or cloud
    folders.

To get a file back, unlock the vault and choose **Save a copy…**. The copy is not encrypted.
The vault also locks by itself. It cannot protect a PC that harmful software already controls.

## Your data

- **Export data** (Privacy screen) saves lists to a ZIP file. It is **not encrypted**.
- **Delete index** removes the folder list, settings, saved searches, tags, collections, bookmarks, notes,
  storage history and the record of moved files. Your files and your profile stay.
- **Settings > Privacy and data** has: forget recent files, add **private folders** (left out of Recent, but
  still searched), and switch off **Remember where files were**.

## Removing Nearfold

Uninstall it from Windows. The box **Delete the application data** is off by default. Switch it on to remove
the index, settings, log and downloaded models too. Your own files and your vault folder are not touched.
