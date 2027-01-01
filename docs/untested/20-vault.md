# Vault: tested in part

Feature: ADV-05. Privacy, Vault. **Use copies or made-up files only**: nobody outside the project has reviewed the
encryption yet, and deleting an original is for good.

- [x] Make a vault. The recovery key is shown once, and no file goes in before two parts of it are typed back.
- [ ] Put a text file, a PDF and a large video in, with "Put in the vault…" in Files. The large one shows progress and can be stopped.
- [ ] Delete an original. It is gone from its folder and from Search, tags and Recent.
- [ ] Try that while the file is open in Word, and with a write-protected file. The original stays and the message is clear.
- [ ] Save a copy to another folder, twice. The second gets a number and the contents are the same as before.
- [ ] Lock and unlock, with the password and with the recovery key. A wrong one is refused.
- [ ] Unlocking takes an acceptable time on the slowest PC you have.
- [ ] Wait until it locks by itself, also after the PC slept.
- [ ] A vault on a memory stick: take it out while the vault is open, put it back, unlock again.
- [ ] End Nearfold in the Task Manager while a large file goes in, and while a copy is saved. Everything is whole afterwards.
- [ ] Uninstall Nearfold with "delete app data". The vault folder is still there and opens after a new installation.

## What happened

1 January 2027, Ubuntu 24.04 in the cloud and the installed app on GitHub's Windows machine, with made-up files. Made
a vault; a wrong part of the recovery key was refused. A text file was put in, its original deleted and gone from
search, and nothing readable was left in the folder of the vault. Its text was shown, a copy saved twice, the vault
locked, a wrong password refused and the right one taken. Large files, memory sticks, sleep and ending Nearfold half
way were not tried. Nobody outside the project has reviewed the encryption yet.
