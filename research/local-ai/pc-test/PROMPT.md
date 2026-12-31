# Prompt for the PC test

Paste everything below the line into the Claude on the Windows PC. The script was tried on Linux only.

---

Test two small AI models on this Windows PC and give me the results to copy. Work only in the new folder
`%USERPROFILE%\nearfold-model-test`. Do not touch any project or other files, do not install anything, and do not
use administrator rights. If something is missing or fails, stop and tell me. Do not work around it.

The test compares Gemma 4 E2B and Qwen3.5 4B with 18 made-up questions in English and Hindi. It runs on this PC only,
and sends none of my files or details anywhere. The program is llama.cpp build b13368 of 16 December 2026, which has the
fixes for the security holes published that month.

**1. Get the test script.** Download these two files (100 KB) into the folder with `curl.exe -fsSL -o`:

- `https://raw.githubusercontent.com/anurag-handique/filepilot/aa54b14f85eca2044d1036e4866ef91dc4c39e3c/research/local-ai/pc-test/run.ps1`
- `https://raw.githubusercontent.com/anurag-handique/filepilot/aa54b14f85eca2044d1036e4866ef91dc4c39e3c/research/local-ai/pc-test/questions.json`

Check them with `Get-FileHash`, and stop if they differ:

- run.ps1: `093842f744d1d8fda9b3134bbd140d3c8084fb35c601de2cfdda2739a65a8d6b`
- questions.json: `ab511ab4e451d1ed75164fd7c625a00e87ba8512b7421766d9db3290e2830e0c`

Read `run.ps1` and tell me in two sentences what it does.

**2. Check the PC.** In the folder, run:

`powershell -NoProfile -ExecutionPolicy Bypass -File run.ps1 check`

That option applies to this one command only and changes no setting. The check downloads nothing. If less than 5 GiB of
memory is free, tell me to close browsers and other large programs, then check again. If it says NOT READY, stop.

**3. Ask me before downloading.** Tell me the free memory and disk space, and that this downloads **5.39 GB**: Gemma 4
E2B 2.62 GB and Qwen3.5 4B 2.74 GB from Docker Hub, and llama.cpp 27 MB from GitHub. Nothing gets installed. Wait for my yes.

**4. Download.** Run the same command with `download` instead of `check`, in the background because it can take long. The
script checks the fingerprint of every file and deletes a wrong one.

**5. Test.** Ask me to plug in the charger and leave the PC alone. Then run the command with `test`, also in the
background. It took about 15 minutes on a cloud machine and may take longer here. It ends with FINISHED.

**6. Give me the results.** Read `results.txt` as UTF-8 and show me all of it in one code block, unchanged, so that I
can copy it. Do not judge the answers or choose a model.

**7. Clean up.** Ask me whether to delete everything. After my yes, check that no `llama-server.exe` from this folder is
still running, then delete only the folder `%USERPROFILE%\nearfold-model-test`. Nothing else was changed.
