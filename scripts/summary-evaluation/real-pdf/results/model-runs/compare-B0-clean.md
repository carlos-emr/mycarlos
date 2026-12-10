| Document | B0 |
|---|---|
| bakeoff-cumulative-lab | 0/4 · act 0/1 · 3 s · 3 q · 4 fl · 166 s |
| bakeoff-discharge-summary | 0/3 · act 0/1 · 2 s · 2 q · 2 fl · 42 s |
| bakeoff-hospital-header | 0/4 · 2 s · 2 q · 2 fl · 30 s |
| bakeoff-lab-report | 0/2 · act 0/1 · 6 s · 6 q · 3 fl · 97 s |
| bakeoff-long-discharge-summary | 0/12 · act 0/7 · 11 s · 11 q · 5 fl · 245 s |
| bakeoff-referral-letter | 0/3 · 5 s · 5 q · 1 fl · 81 s |

Cells: must-haves found/total · patient actions found/total · sentences · quotes found · flags · seconds (capped: stopped at the token cap; cut: the end was not read; gap: the last page read after a gap).

| Run | must-haves | actions | quotes found | flags | median s | capped | cut | gap | failed | reviewed wrong | verdict |
|---|---|---|---|---|---|---|---|---|---|---|---|
| B0 | 0/28 | 0/10 | 100.0% | 17 | 89 | 0 | 0 | 0 | 0 | not reviewed | baseline |

Helper memory (MiB; per-document peaks are each document's own, reset before it):

| Run | model file | after load | median document peak | highest document peak | highest above the model file (app allows 1536) | lowest available |
|---|---|---|---|---|---|---|
| B0 | 2873 | 3177 | 3461 | 3466 (new-long-hospital-record) | 592 | 2520 |

Current review sheet: review.csv
