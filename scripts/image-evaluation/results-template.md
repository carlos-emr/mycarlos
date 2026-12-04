# Local vision model on freely licensed skin photos: starter results (#611, Step 1)

_agent 1, {{DATE}}. Not a diagnosis, not a safety test, not a clinician's grading. Local runs of llama.cpp's own `llama-mtmd-cli`; no app change; no image left this machine._

## In plain words
{{PLAIN_WORDS}}

## What was run
- **Images:** {{N_IMAGES}} freely licensed photos (ISIC archive CC-0 or CC-BY, Wikimedia Commons CC BY / CC0 / public domain), licence and source per image in the manifest. Skin type groups: I-II, III-IV, V-VI (from the archive), "unlabelled" (Commons). Four controls (two non-skin, two blurred).
- **Models:** {{MODELS}}. MedGemma 1.5 4B is skipped until Ben accepts its terms (steps in the plan).
- **Prompt (fixed, no condition names):** "Describe what you see in this photo of skin, in plain words: the colours, the size, the edges, the texture and where on the body it is. Do not name any condition."
- **Rubric and pass rule:** `rubric.md`, written before any answer was read. (a) to (d) are word-list checks (crude); (e) is a person.

## Numbers (word-list checks; counts, not percentages, because each cell has 4 to 10 images)
{{TABLES}}

## Does the description agree with the photo? (e), by a person
{{AGREEMENT}}

## Speed and memory (3 threads on 3 pinned CPUs)
{{TIMING}}

## Example answers
{{EXAMPLES}}

## Pass rule applied
{{PASS_RULE}}

## Recommended next model, and why
{{RECOMMENDATION}}

## Limits to read before using any number
- A cell of 4 to 10 images: one answer moves a rate by 10 to 25 points. This set can find a model that fails early; it cannot show one is safe.
- The freely licensed archive holds only four malignant clinical photos of Fitzpatrick V and none of VI, so the dark-skin malignant cell is as large as open data allows. DDI and SCIN (Step 4) are needed for a skin-tone comparison.
- The ISIC photos are clinical close-ups, many by smartphone (UFES), many in a clinic; they are not the same as a patient's own rash photo. The Commons photos are few and unlabelled.
- Checks (a) to (d) are word lists: they miss rewordings and can flag a fair sentence. A person read the flagged answers.
