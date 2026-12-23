- The task ledger watchdog and the mail courier leave no defunct child
  processes behind. Before, each watchdog pass could leave several, until the
  machine reached its process limit and no program could start.
