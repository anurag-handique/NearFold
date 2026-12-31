# Voice: not tested yet

Feature: VOI-01 to VOI-05. Settings, Voice. Needs the installer from `npm run bundle` and a microphone. Nobody has tried a
real microphone or a Windows voice yet: the automated tests use recorded speech, on Linux.

- [ ] Settings, Voice: switch it on and download the English model. Nothing is downloaded before you agree.
- [ ] Hold Ctrl+Space, say "find my electricity bill" and let go. The words appear and Nearfold searches for them.
- [ ] The same with the Talk button. Pressing it again ends the recording.
- [ ] Windows shows its microphone sign only while the panel says that Nearfold listens.
- [ ] Esc, another window in front, and locking Nearfold each close the microphone and nothing is searched.
- [ ] Download the Hindi model, choose Hindi, and say a request in Hindi.
- [ ] No microphone, or Windows not allowing it: the message says what to do.
- [ ] With an answer model: say "rename the files in Downloads by date". A plan appears, and nothing changes without your click.
- [ ] Switch on "Read answers aloud". The answer to a spoken request is read with a Windows voice, and Esc stops it.
- [ ] Take the PC off the internet. Everything above still works, except downloading.
- [ ] Watch the memory in the Task Manager: a few minutes after talking, `nearfold-speech-host` is gone.

## What happened

Nothing written yet. For each try: the date, the PC, and what went wrong if it failed.
