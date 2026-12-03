- The Claude Desktop extension has a new setting, **Allow creating ledgers and stock items in Tally (needs voucher
  posting on)**, off by default (part of #1381). It turns on `prepare_ledger_creates`, `post_ledger_creates`,
  `prepare_stock_item` and `post_stock_item`, and only while **Allow voucher posting, one voucher or a batch of up to
  50** is also on. Each create is shown in its own approval window before it is sent, and ComplyEaze Bridge has no
  tool to delete a ledger or stock item: correct a wrong one by hand in Tally. Before, these tools needed
  `BRIDGE_AGENT_ENABLE_MASTER_WRITES=true` set outside the extension. That variable now reads an empty value, or the
  extension's unresolved placeholder, as off instead of stopping startup. The creates have been tried only on synthetic
  companies; the setting itself has not yet been tried in Claude Desktop.
