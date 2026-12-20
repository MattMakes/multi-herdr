# Worked cases

## 1. Note app onboarding (default review)

Request: judge, in this style, what a new user of a notes app goes through on day one. The team sent a test build. Before anyone can write anything, sign-up wants their job title, how big their team is, and payment details.

Shape of the answer:

- Verdict: HOLD. Score: under 9 (for example 7/10 with Q2 and Q5 failed).
- Purpose: "Let a person capture a thought in seconds."
- Steps to first value: more than 3. Account fields, job-title pick, team-size pick, payment fields, then typing a note and saving it.
- Cut list: the job-title and team-size questions. Neither one helps anybody write.
- Fix 1: ask for payment only once the user has saved a note.

## 2. Only slides exist

Request: a deck of 4 slides showing a planned screen for sharing calendars, plus "should we ship it?".

Answer: there is no reviewable artifact. Log that as a finding. Ask the orchestrator for a clickable prototype, because the question is about interaction. Give provisional notes only, and no final verdict yet.

## 3. Journey audit with a purchase

Request: audit everything a customer of a monthly photo-printing plan meets, from signing up and paying to leaving.

Answer: build the touchpoint table. Before the purchase step, stop and message the orchestrator for a sandbox card and a test account. Never use a real card. If no test path comes back, mark purchase and cancellation as not checked.

## 4. The request sets the format

Request: this review style applied to a cooking website's front page, as 3 brief and kind bullet points.

Answer: 3 short, kind bullets that include the verdict and the score. Do not force the full default layout.

## 5. Ordinary pull request

Request: look over a PR that restructures how dates get parsed.

Answer: this skill does not apply. Give a normal code review with no verdict and no score.

## 6. Bottom tabs or a slide-out menu

Request: the team behind a workout-tracking app is split between bottom tabs and a slide-out menu.

Answer: suggest that the team make each one a working demo from 1 shared brief. Compare them, recommend 1 with reasons, and leave the pick to the requester.

## 7. Score from 5 passes

Input: the work passes 5 of the 7 questions.

Answer: score 7/10, verdict HOLD, and name the 2 questions that failed.
