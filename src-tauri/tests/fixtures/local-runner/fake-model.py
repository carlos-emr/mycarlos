#!/usr/bin/env python3
"""A fake AI model for src-tauri/src/local_runner.rs's tests (#172).

Speaks the runner's line contract and nothing else: one hello line on
start, then one JSON answer line per JSON request line. It never reads a
file or opens a connection. Modes, by argument:
  (none)            answers at once
  --slow SECONDS    waits that long before each answer (for cancel tests)
  --mute            never greets (for the start timeout test)
  --unlocated       answers with a quote the document does not contain
  --long-line       answers with one line far over the runner's limit
  --refuse          answers every request with a long error text
  --spawn-child F   starts a long-running child and writes its pid to F
  --allocate N      takes N bytes of memory before greeting
  --read-all        reads every page (otherwise the first page only)
  --cut-first       reads only the start of the first page
  --last-page N     names page N as the last read, whatever was sent
  --head-tail       reads the first page and the last one, named as read after a gap
  --tail-page N     names page N as that last page, whatever was sent
  --quote-unread    adds a sentence quoting a page it did not read
  --absence         adds a sentence about what the document does not say, with a quote it does not contain
  --absence-found   adds a sentence about what the document does not say, with a quote the document DOES contain
                    (its first words) that says nothing of the kind
  --absence-normal  adds a sentence about what the report does not describe, with a quote the document contains
                    that states it in positive words (the first sentence, "... was normal")
  --negative-finding adds a negative result ("does not show any sign of ..."), with a quote it does not contain
  --gist            adds a general point that follows the idea of the letter, with a quote it does not contain
  --read-fd         explains with the first bytes of descriptor 3
  --greet-after S   waits that long before greeting (for the lock-during-start test)
  --progress        says how far it is before answering, as the real helper does: reading
                    1100 prompt tokens in three batches, then each sentence of the cap
  --progress-line T writes line T, with ID replaced by the request's id, before the answer
  --progress-other  writes a valid progress line of another request's id first
  --progress-every S  writes a reading line every S seconds, forever (for the time limit)
  --deaf            greets, then never reads its input (for the full-pipe lock test, #682)
  --deaf-answers    greets, never reads its input, but answers request 1 (the first a runner
                    sends) with a model error, as a helper that answers without reading would
  --closes-input    closes its input, greets and waits: every write to it fails
  --answer-other    writes a whole answer of another request's id first (#691)
  --chatter N F     after greeting, writes N lines of 1 MiB unasked, then creates file F (only
                    once all N are written, so F missing means the writes are held up), then
                    reads as usual (#691)
"""
import json
import sys
import time

args = sys.argv[1:]
slow = float(args[args.index("--slow") + 1]) if "--slow" in args else 0.0
if "--allocate" in args:
    try:
        held = bytearray(int(args[args.index("--allocate") + 1]))
    except MemoryError:
        sys.exit(3)
if "--spawn-child" in args:
    import subprocess

    child = subprocess.Popen(["sleep", "600"])
    with open(args[args.index("--spawn-child") + 1], "w") as pid_file:
        pid_file.write(str(child.pid))
if "--mute" in args:
    time.sleep(3600)
    sys.exit(0)
if "--greet-after" in args:
    time.sleep(float(args[args.index("--greet-after") + 1]))
if "--closes-input" in args:
    # Before the greeting: the runner sends nothing until it has one, so its first write
    # always meets a closed pipe.
    import os

    os.close(0)

print(json.dumps({"hello": "mycarlos-model/1",
                  "model": {"name": "FAKE model", "sha256": "0" * 64}}), flush=True)

if "--deaf" in args:
    time.sleep(3600)
    sys.exit(0)
if "--deaf-answers" in args:
    # Late enough that the runner's write is already stuck on the full pipe.
    time.sleep(0.3)
    print(json.dumps({"id": 1, "error": "FAKE answer to a request it never read"}), flush=True)
    time.sleep(3600)
    sys.exit(0)
if "--closes-input" in args:
    time.sleep(3600)
    sys.exit(0)
if "--chatter" in args:
    at = args.index("--chatter")
    for n in range(int(args[at + 1])):
        print(json.dumps({"id": 0, "progress": "reading", "done": n, "total": 1,
                          "pad": "z" * (1024 * 1024)}), flush=True)
    with open(args[at + 2], "w") as done:
        done.write("all written")

for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    request = json.loads(line)
    if slow:
        time.sleep(slow)
    if "--progress-other" in args:
        print(json.dumps({"id": request["id"] + 1000, "progress": "reading", "done": 1,
                          "total": 1}), flush=True)
    if "--answer-other" in args:
        print(json.dumps({"id": request["id"] + 1000, "text": "FAKE answer to another request"}),
              flush=True)
    if "--progress-every" in args:
        every = float(args[args.index("--progress-every") + 1])
        done = 0
        while True:
            done += 1
            print(json.dumps({"id": request["id"], "progress": "reading", "done": done,
                              "total": 8000}), flush=True)
            time.sleep(every)
    if "--progress" in args:
        for done in (512, 1024, 1100):
            print(json.dumps({"id": request["id"], "progress": "reading", "done": done,
                              "total": 1100}), flush=True)
    if "--progress-line" in args:
        template = args[args.index("--progress-line") + 1]
        print(template.replace("ID", str(request["id"])), flush=True)
    if "--long-line" in args:
        print(json.dumps({"id": request["id"], "text": "x" * (5 * 1024 * 1024)}), flush=True)
        continue
    if "--refuse" in args:
        print(json.dumps({"id": request["id"], "error": "FAKE refusal " + "y" * 1000}),
              flush=True)
        continue
    if request.get("tool") == "summary":
        pages = request.get("pages", [])
        read = pages if "--read-all" in args else pages[:1]
        tail = None
        if "--head-tail" in args and len(pages) > 1:
            read, tail = pages[:1], pages[-1]["index"]
            if "--tail-page" in args:
                tail = int(args[args.index("--tail-page") + 1])
        text = "\n\n".join(page["text"] for page in read + [p for p in pages[1:] if p["index"] == tail])
        last = read[-1]["index"] if read else 0
        if "--last-page" in args:
            last = int(args[args.index("--last-page") + 1])
        sentences = [s.strip() for s in text.replace("\n", " ").split(". ") if s.strip()]
        answer = []
        for sentence in sentences[: request.get("maxSentences", 5)]:
            words = sentence.split()
            quote = " ".join(words[:3])
            if "--unlocated" in args:
                quote = "FAKE words the document never says"
            answer.append({"text": f"In short: {sentence.rstrip('.')}.", "quote": quote})
        if "--progress" in args:
            cap = min(max(request.get("maxSentences", 5), 1), 10)
            for done in range(1, len(answer) + 1):
                print(json.dumps({"id": request["id"], "progress": "writing", "done": done,
                                  "total": cap}), flush=True)
        if "--absence" in args:
            answer.append({"text": "The document does not give instructions for taking medicine.",
                           "quote": "FAKE words the document never says"})
        if "--absence-found" in args:
            answer.append({"text": "The document does not give instructions for the patient to do.",
                           "quote": " ".join(text.split()[:3])})
        if "--absence-normal" in args:
            answer.append({"text": "The report does not describe any abnormal result.",
                           "quote": sentences[0]})
        if "--negative-finding" in args:
            answer.append({"text": "The report does not show any sign of celiac disease.",
                           "quote": "FAKE words the document never says"})
        if "--gist" in args:
            answer.append({"text": "The letter is about the patient's recent visit to the clinic.",
                           "quote": "FAKE words the document never says"})
        if "--quote-unread" in args and len(pages) > 1:
            answer.append({"text": "In short: the clinic phoned.", "quote": pages[1]["text"][:20]})
        reply = {"id": request["id"], "sentences": answer, "lastPage": last,
                 "lastPageCut": "--cut-first" in args}
        if tail is not None:
            reply["tailPage"] = tail
        print(json.dumps(reply), flush=True)
    elif request.get("tool") == "explain":
        if "--read-fd" in args:
            import os
            text = os.read(3, 64).decode()
        else:
            text = f"FAKE: {request.get('term', '')} means something plain."
        print(json.dumps({"id": request["id"], "text": text}), flush=True)
    else:
        print(json.dumps({"id": request.get("id"), "error": "unknown tool"}), flush=True)
