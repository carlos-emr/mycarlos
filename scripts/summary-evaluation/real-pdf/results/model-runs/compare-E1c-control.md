| Document | E1c-control |
|---|---|
| bakeoff-cumulative-lab | 0/4 · act 0/1 · 4 s · 4 q · 3 fl · 190 s |
| bakeoff-discharge-summary | 0/3 · act 0/1 · 5 s · 3 q · 3 fl · 56 s |
| bakeoff-lab-report | 0/2 · act 0/1 · 4 s · 4 q · 4 fl · 55 s |
| bakeoff-long-discharge-summary | 0/12 · act 0/7 · 11 s · 10 q · 13 fl · 208 s |

Cells: must-haves found/total · patient actions found/total · sentences · quotes found · flags · seconds (capped: stopped at the token cap; cut: the end was not read; gap: the last page read after a gap).

| Run | must-haves | actions | quotes found | flags | median s | capped | cut | gap | failed | reviewed wrong | verdict |
|---|---|---|---|---|---|---|---|---|---|---|---|
| E1c-control | 0/21 | 0/10 | 87.5% | 23 | 123 | 0 | 0 | 0 | 0 | not reviewed | baseline |

Helper memory (MiB; per-document peaks are each document's own, reset before it):

| Run | model file | after load | median document peak | highest document peak | highest above the model file (app allows 1536) | lowest available |
|---|---|---|---|---|---|---|
| E1c-control | 2873 | 3167 | 3364 | 3371 (bakeoff-long-discharge-summary) | 497 | 4296 |

Current review sheet: review.csv
