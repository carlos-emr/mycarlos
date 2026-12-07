| Document | E1-realpdf |
|---|---|
| bakeoff-cumulative-lab | 0/4 · act 0/1 · 11 s · 5 q · 9 fl · 488 s |
| bakeoff-discharge-summary | 0/3 · act 0/1 · 8 s · 7 q · 3 fl · 95 s |
| bakeoff-hospital-header | 0/4 · 4 s · 4 q · 3 fl · 40 s |
| bakeoff-lab-report | 0/2 · act 0/1 · 4 s · 4 q · 4 fl · 85 s |
| bakeoff-long-discharge-summary | 0/12 · act 0/7 · 11 s · 2 q · 11 fl · 221 s |
| bakeoff-referral-letter | 0/3 · 5 s · 5 q · 3 fl · 95 s |

Cells: must-haves found/total · patient actions found/total · sentences · quotes found · flags · seconds (capped: stopped at the token cap; cut: the end was not read; gap: the last page read after a gap).

| Run | must-haves | actions | quotes found | flags | median s | capped | cut | gap | failed | reviewed wrong | verdict |
|---|---|---|---|---|---|---|---|---|---|---|---|
| E1-realpdf | 0/28 | 0/10 | 62.8% | 33 | 95 | 0 | 0 | 0 | 0 | not reviewed | baseline |

Helper memory (MiB; per-document peaks are each document's own, reset before it):

| Run | model file | after load | median document peak | highest document peak | highest above the model file (app allows 1536) | lowest available |
|---|---|---|---|---|---|---|
| E1-realpdf | 2873 | 3166 | 3363 | 3370 (bakeoff-referral-letter) | 496 | 5088 |

Current review sheet: review.csv
