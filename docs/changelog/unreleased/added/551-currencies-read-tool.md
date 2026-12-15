- A new read-only tool, `currencies`, lists a company's Currency masters as Tally holds them today:
  each one's name (Tally's symbol, not an ISO code), mailing name, decimal places and whether it is
  the company's base currency, and, on a book with more than one master, each one's original name.
  It sends no new request: it is the currency read `outstandings` already sends, and `vouchers` and
  `trial_balance` send on a book with foreign-currency entries or several masters (#551), and it
  marks the base by the company's own currency name, as that read does. A name, mailing name or
  original name holding a question mark or a replacement character, text Tally could not export,
  or a control, bidirectional or invisible character refuses the whole list with a cause naming
  the field (`currency_original_name_lossy` and the like). Tested on the answers captured from two
  synthetic books on TallyPrime 7.1 Silver; the tool has not been run against a live Tally.
