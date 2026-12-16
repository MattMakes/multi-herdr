# Whole-journey audit

Use this for a request to audit every stage a customer passes through.

## Touchpoint table

Make 1 row for each place the customer meets the product, from the first ad they see to the email that tries to win them back after they leave. Typical rows:

1. Ad or first mention
2. Landing page
3. Sign-up
4. Onboarding and first use
5. Daily use
6. Purchase or upgrade
7. Receipt and billing emails
8. Support contact
9. Cancellation
10. Data export
11. Win-back email

Columns:

| Touchpoint | Owner | Designed on purpose? | Matches the promise? | Quality vs. best screen (0-10) |
|------------|-------|----------------------|----------------------|--------------------------------|

- **Owner**: the team or person responsible. Write "nobody" if no one owns it. That is a finding.
- **Designed on purpose?**: yes, or no if it is a default nobody chose.
- **Matches the promise?**: does it keep what the marketing said?
- **Quality**: 10 means as good as the product's best screen.

The journey score is the lowest row score, not the average. A journey score under 9, or any row marked **not checked**, makes the verdict of a whole-journey review HOLD. Under the table, name the weakest touchpoint, its owner and the fix for it.

## Payment and account safety

These rules have no exception.

- Never spend real money. Never type a real card number. Never change, upgrade, downgrade or close a real account.
- Before a step that buys, subscribes, changes an account or cancels, stop. Send a message to the orchestrator that names the step. Ask for a sandbox payment method and a test account.
- Use only the sandbox method and test account that come back.
- If no safe test path comes back, skip the step. Mark it **not checked** in the table and in the review, and say why.
- Review a skipped step from what you can see without acting, such as the cancel page text or the pricing page. Label those notes as unverified.
