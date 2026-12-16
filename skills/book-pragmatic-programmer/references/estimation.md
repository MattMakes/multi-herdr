# Estimation

## Before estimating

1. Ask what the estimate will be used for. Choose the unit to match the precision needed (days, weeks or months).
2. Pin down what is in, what is out, the assumptions, the quality level and the dependencies.
3. Break the work into pieces no bigger than 1 day each.
4. Report a range and a confidence. Never report 1 bare number. If the user insists on 1 number, still give the range and say that a single figure implies precision that does not exist.

## Three-point estimate

Inputs per task: optimistic O, most likely M, pessimistic P.

First check the inputs. If P < O, stop. Ask for corrected inputs and compute nothing.

- Expected value E = (O + 4M + P) / 6
- Standard deviation SD = (P - O) / 6
- Typical range: E - SD to E + SD. Worst case: P.

### Example, 1 task

O = 2, M = 5, P = 14 days.

- E = (2 + 20 + 14) / 6 = 36 / 6 = 6 days
- SD = (14 - 2) / 6 = 2 days
- Range about 4 to 8 days. Worst case 14 days.

### Example, invalid input

O = 9, M = 6, P = 4 days. P is below O. Ask for corrected inputs. Compute nothing.

## Several independent tasks

- Total E = sum of each task's E.
- Total SD = sqrt(SD1² + SD2² + ...), the root of the summed squares.

### Example, 2 tasks

| Task | O | M | P |
| --- | --- | --- | --- |
| A | 1 | 2 | 7 |
| B | 3 | 4 | 11 |

- A: E = (1 + 8 + 7) / 6 = 2.67. SD = 6 / 6 = 1.
- B: E = (3 + 16 + 11) / 6 = 5. SD = 8 / 6 = 1.33.
- Total E = 2.67 + 5 = 7.67 days.
- Total SD = sqrt(1² + 1.33²) = sqrt(1 + 1.78) = sqrt(2.78), about 1.67 days.

## Calibration from past estimates

For each past entry, ratio = actual / estimate. Then:

- Bias = mean of the ratios.
- Consistency = spread of the ratios (lowest to highest, or standard deviation).
- Pattern = ratios grouped by task type, when types are given.

Multiply new estimates by the bias until the bias changes.

### Example

| Estimate | Actual | Ratio |
| --- | --- | --- |
| 4 | 6 | 1.5 |
| 2 | 2 | 1.0 |
| 5 | 8.5 | 1.7 |

Mean ratio = (1.5 + 1.0 + 1.7) / 3 = 4.2 / 3 = 1.4. Multiply new estimates by 1.4.
