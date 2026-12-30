- The skill `safe-swap` has 2 rules for the removal of dead code. A worker
  removes code that only tests call, and it removes a suppression that hides
  dead code. Before, it left both for somebody else to decide.
