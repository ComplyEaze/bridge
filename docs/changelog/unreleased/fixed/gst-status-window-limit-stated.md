- `gst_status` and `gst_uncertain_vouchers` now say in their `from` and `to` descriptions that a
  window holds at most 93 days, and a window over it is refused as `gst_status_window_too_long`
  with `window_days` (the days asked and the most read) and a step that asks for a shorter
  window. Nothing is read from Tally, as before.
