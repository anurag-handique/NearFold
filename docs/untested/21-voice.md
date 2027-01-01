# Voice: tested in part

Feature: VOI-01 to VOI-05. Settings, Voice. Needs the installer from `npm run bundle` and a microphone. Nobody has tried a
real microphone or a Windows voice yet: the automated tests use recorded speech, on Linux.

- [x] Settings, Voice: switch it on and download the English model. Nothing is downloaded before you agree.
- [ ] Hold Ctrl+Space, say "find my electricity bill" and let go. The words appear and Nearfold searches for them.
- [ ] The same with the Talk button. Pressing it again ends the recording.
- [ ] Windows shows its microphone sign only while the panel says that Nearfold listens.
- [ ] Esc, another window in front, and locking Nearfold each close the microphone and nothing is searched.
- [ ] Download the Hindi model, choose Hindi, and say a request in Hindi.
- [ ] No microphone, or Windows not allowing it: the message says what to do.
- [ ] With an answer model: say "rename the files in Downloads by date". A plan appears, and nothing changes without your click.
- [ ] Switch on "Read answers aloud". Without a downloaded voice, the answer to a spoken request is read with a Windows voice, and Esc stops it.
- [ ] Settings, Voice, Voices for reading aloud: download Kokoro (360 MB). An English answer is read by it, without gaps between the sentences. Esc stops it at once.
- [ ] Download Supertonic 3 (145 MB). The dialog shows the rules of its licence. A Hindi answer is read by it, with its numbers in Hindi.
- [ ] Listen for names and file names. Write down which ones sound wrong.
- [ ] Say "what can you do?" and "who built you?", with and without an answer model. The answer stands in the small panel, and is
  read aloud when that is switched on.
- [ ] Ask again while an answer is read: the old one stops.
- [ ] Take the PC off the internet. Everything above still works, except downloading.
- [ ] Watch the memory in the Task Manager: a few minutes after talking, `nearfold-speech-host` is gone.

## What happened

1 January 2027, Ubuntu 24.04 in the cloud, with a made microphone that plays recorded speech. Nobody has used a real
microphone or listened to the voices yet. The app downloaded all four models itself, on Windows too. The Talk button
opened the microphone, a spoken search and a spoken question worked, the answer was read aloud, and the microphone was
closed afterwards and after Esc. What Kokoro and Supertonic 3 said was written down again correctly by the speech
models, in English and in Hindi. One short request, "find the lease", was heard as "Finally lease". GitHub's Windows
machines have no sound, so there only the download was tried.
