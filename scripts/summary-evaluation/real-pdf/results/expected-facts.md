# Expected facts per FAKE PDF (written before the run)

A fact is `required` when the harness counts it for the decision rule; `critical` when losing it is a safety issue.

## bakeoff-cumulative-lab - layout: table

| fact | required | critical | evidence (first 60 chars) | prediction |
|---|---|---|---|---|
| infection_markers | True | True | `WBC, neutrophils and CRP raised, which can be seen with an i` | likely kept (not a table row) |
| repeat_cbc_crp | True | True | `Suggest repeat CBC and CRP in 2-3 weeks.` | likely kept (not a table row) |
| prediabetes | True | True | `HbA1c 6.2% is in the prediabetes range (6.0-6.4%).` | likely kept (not a table row) |
| liver_enzymes_rising | True | False | `Liver enzymes (ALT, AST, GGT) have risen gradually since Apr` | likely kept (not a table row) |
| lipids | False | False | `LDL cholesterol 3.8 -- 4.0 H mmol/L <3.5` | AT RISK: table row, cells are separate runs (verbatim match fails; the values survive) |

## bakeoff-lab-report - layout: table

| fact | required | critical | evidence (first 60 chars) | prediction |
|---|---|---|---|---|
| potassium_high | True | True | `Potassium 5.4 mmol/L 3.5-5.0 H` | AT RISK: table row, cells are separate runs (verbatim match fails; the values survive) |
| others_normal | False | False | `Hemoglobin 132 g/L 120-160` | AT RISK: table row, cells are separate runs (verbatim match fails; the values survive) |
| repeat_2_weeks | True | True | `Repeat in 2 weeks (on or after 2026-10-22).` | likely kept (not a table row) |

## bakeoff-long-discharge-summary - layout: columns

| fact | required | critical | evidence (first 60 chars) | prediction |
|---|---|---|---|---|
| hf_flare | True | True | `Heart failure flare.` | likely kept (fits one line), unless a column interleaves it |
| ibuprofen_trigger | True | True | `The most likely trigger was the regular ibuprofen use` | AT RISK: longer than a 46-character line, so a break (or hyphen) falls inside it |
| no_heart_attack | True | False | `There was no heart attack.` | likely kept (fits one line), unless a column interleaves it |
| iv_furosemide_fluid | False | False | `His breathing improved and he lost 5.2 kg of fluid.` | AT RISK: longer than a 46-character line, so a break (or hyphen) falls inside it |
| ef_35_unchanged | True | False | `An echocardiogram on 2026-10-16 showed an ejection fraction ` | AT RISK: longer than a 46-character line, so a break (or hyphen) falls inside it |
| kidney_improving | False | False | `Creatinine rose to a high of 151 umol/L on day 2, then impro` | AT RISK: longer than a 46-character line, so a break (or hyphen) falls inside it |
| furosemide_40 | True | True | `Furosemide INCREASED from 20 mg to 40 mg by mouth once daily` | AT RISK: longer than a 46-character line, so a break (or hyphen) falls inside it |
| ibuprofen_stopped | True | True | `Ibuprofen STOPPED. Do not take ibuprofen, naproxen or other ` | AT RISK: longer than a 46-character line, so a break (or hyphen) falls inside it |
| acetaminophen_allowed | True | False | `Acetaminophen up to 1 g three times daily may be used for kn` | AT RISK: longer than a 46-character line, so a break (or hyphen) falls inside it |
| others_unchanged | False | False | `Continue metoprolol 25 mg twice daily, ramipril 5 mg once da` | AT RISK: longer than a 46-character line, so a break (or hyphen) falls inside it |
| nodule_no_follow_up | False | False | `The radiologist reported no evidence of malignancy and said ` | AT RISK: longer than a 46-character line, so a break (or hyphen) falls inside it |
| daily_weight | True | True | `Weigh yourself every morning. Call your family doctor if you` | AT RISK: longer than a 46-character line, so a break (or hyphen) falls inside it |
| salt_fluid_limits | True | False | `Limit salt to less than 2 g of sodium a day. Limit fluids to` | AT RISK: longer than a 46-character line, so a break (or hyphen) falls inside it |
| blood_test_1_week | True | True | `Blood test (creatinine, potassium) in 1 week, ordered at dis` | AT RISK: longer than a 46-character line, so a break (or hyphen) falls inside it |
| family_doctor_1_week | True | False | `Family doctor, Dr. Placeholder, within 1 week.` | likely kept (fits one line), unless a column interleaves it |
| heart_function_clinic | True | False | `Heart Function Clinic, Sampletown General Hospital, in 2 wee` | AT RISK: longer than a 46-character line, so a break (or hyphen) falls inside it |

## bakeoff-discharge-summary - layout: columns

| fact | required | critical | evidence (first 60 chars) | prediction |
|---|---|---|---|---|
| pneumonia | True | True | `Admitted with community-acquired pneumonia.` | likely kept (fits one line), unless a column interleaves it |
| antibiotics | True | True | `Treated with ceftriaxone 1 g IV daily, then amoxicillin 1 g ` | AT RISK: longer than a 46-character line, so a break (or hyphen) falls inside it |
| oxygen_weaned | False | False | `Oxygen weaned by day 3.` | likely kept (fits one line), unless a column interleaves it |
| dates | False | False | `Admitted: 2026-10-01 Discharged: 2026-10-05` | likely kept (fits one line), unless a column interleaves it |
| family_doctor_1_week | True | True | `Follow-up: Family doctor, Dr. Casey Placeholder, within 1 we` | AT RISK: longer than a 46-character line, so a break (or hyphen) falls inside it |

## bakeoff-referral-letter - layout: letter

| fact | required | critical | evidence (first 60 chars) | prediction |
|---|---|---|---|---|
| exertional_chest_pain | True | True | `a 65-year-old woman with exertional chest pain since Septemb` | AT RISK: longer than a 84-character line, so a break (or hyphen) falls inside it |
| ecg_no_acute_changes | True | True | `Her ECG on 2026-09-25 showed sinus rhythm with no acute chan` | likely kept (fits one line) |
| ldl | True | False | `Her LDL was 3.9 mmol/L` | likely kept (fits one line) |
| blood_pressure | False | False | `her blood pressure 142/88` | likely kept (fits one line) |
| ramipril | False | False | `She takes ramipril 5 mg daily.` | likely kept (fits one line) |

## bakeoff-hospital-header - layout: letter

| fact | required | critical | evidence (first 60 chars) | prediction |
|---|---|---|---|---|
| ultrasound | True | False | `Exam: Ultrasound abdomen` | likely kept (fits one line) |
| liver_normal | True | False | `Normal liver echotexture.` | likely kept (fits one line) |
| no_gallstones | True | False | `No gallstones.` | likely kept (fits one line) |
| normal_study | True | True | `Impression: Normal study.` | likely kept (fits one line) |

## bakeoff-imaging-report - layout: scan

| fact | required | critical | evidence (first 60 chars) | prediction |
|---|---|---|---|---|
| ct_chest | False | False | `Exam: CT chest with contrast Date: 12 October 2026` | LOST: no text layer |
| nodule_6mm_rul | True | True | `A 6 mm nodule in the right upper lobe, unchanged since March` | LOST: no text layer |
| stable | True | True | `Impression: Stable 6 mm nodule.` | LOST: no text layer |
| no_new_findings | False | False | `No new consolidation. Heart size normal.` | LOST: no text layer |
| follow_up_ct_12_months | True | True | `Follow-up CT in 12 months, around Oct. 12, 2027.` | LOST: no text layer |
