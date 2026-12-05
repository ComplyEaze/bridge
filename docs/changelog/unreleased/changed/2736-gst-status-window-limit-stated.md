- `gst_status` and `gst_uncertain_vouchers` now say in their `from` and `to` descriptions that a
  window holds at most 93 days, and a window over it is refused as `gst_status_window_too_long`
  with `window_days` (the days asked and the most read) and a step that asks for a shorter
  window; nothing is read from Tally, as before. `vouchers` also says in its `include_gst_details`
  description that a Cess head's valuation type can come back as U+FFFD `#4;` followed by the
  value, which is how a read marks Tally's reserved `&#4;` value (#2736).
