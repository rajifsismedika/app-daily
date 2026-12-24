Real TaskMgr (Go + htmx) responses captured 2026-12-24 for task MelawaiProduct-FEATURE-00136.
Blank lines inside the real HTML (empty Go template branches) were trimmed; structure and text are unchanged.
- worklog_new_form.html   GET  /tasks/{id}/worklogs/new
- worklog_edit_form.html  GET  /tasks/{id}/worklogs/{trx}/edit
- worklog_card_after_create.html  response of POST /tasks/{id}/worklogs  (description=Test&date=2026-05-01&hours=1) -> new row #152043
- worklog_card_after_edit.html    response of POST /tasks/{id}/worklogs/152043  (description=Test Edit&date=2026-05-01&hours=1.00) -> row shows "(edited)" + history button
Failure responses are NOT captured yet.
