# Profile, password and Windows Hello: tested in part

Features: APP-05, ADV-05 (D-31). Settings, Profile and lock. Windows Hello could not be tried on the build machines, which
have none.

- [ ] Start with an index from before. The profile and the password are asked for once, and not at the next start.
- [ ] Start without an index. They come after the folders, with the index progress at the bottom left, and then "Building your index".
- [ ] "Not now" on the profile and on the password. Nothing is asked at the next start, and Settings says "No name yet".
- [ ] Choose a photo from a phone, held upright. It is upright here too, and is still there after a restart.
- [ ] Set a password and restart. Nothing but your name and picture is shown before the password. No notification with a name appears while it is locked.
- [ ] Forget the password: the recovery key opens it, and "Change password…" accepts the key as the old one.
- [ ] Switch on Windows Hello. Windows asks at once. After a restart, "Use Windows Hello" opens Nearfold, with a face or finger and with the PIN.
- [ ] Cancel the question of Windows. Nearfold stays locked and the password works.
- [ ] On a PC without Windows Hello, Settings says how to set it up, or shows nothing.
- [ ] Wait until it locks by itself, also after the PC slept.
- [ ] A lock that was made with the vault in an earlier version still opens, and "Change password…" gives Nearfold its own.

## What happened

1 January 2027, Ubuntu 24.04 in the cloud and the installed app on GitHub's Windows machine, with made-up files. The
profile and the password were asked for after Welcome and before the folders. With a password set, only the name was
shown while locked, and the core refused to search. A wrong password was refused; the right one and the recovery key
opened it. Changing the password gave a new key, and turning it off worked. The cloud machines have no Windows Hello,
and say so.
