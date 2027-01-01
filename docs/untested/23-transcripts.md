# Transcripts: tested in part

Feature: DOC-11. Needs the installer from `npm run bundle` and a speech model from Settings, Voice. The automated tests use
recorded sentences, on Linux. Nobody has tried a real meeting or a long video yet.

- [ ] Choose a voice message or recording, press Transcribe in its details and choose the language. The progress is shown.
- [x] Search for a word that was said. The hit shows the time, such as "At 3:15", and the word is said there.
- [ ] The same with a video (MP4 or MKV), and with a Hindi recording and the Hindi model.
- [ ] A long recording, an hour or more: Nearfold stays quick, and Stop ends it.
- [ ] Press Transcribe for three files. They are done one after the other.
- [ ] A recording with only music, and a video without sound: the message is clear and nothing is made up.
- [ ] Take the PC off the internet. Transcribing still works.

## What happened

1 January 2027, Ubuntu 24.04 in the cloud: a recording of 10 seconds and two of 15, one of them in Hindi, were written
down with their times. English words are written the American way, so "harbour" is not found where "Harbor" was
written. The installed app on GitHub's Windows machine wrote down the 15 second English recording too, and the search
found a word in it with its time. Long recordings and real meetings were not tried.
