- The tabs and browser contexts that a worker opens with the `chrome-devtools`
  MCP server now close when its connection ends, also after SIGKILL. Before,
  they stayed in the shared Chrome, which could grow to many GB.
