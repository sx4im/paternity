# humanize-ts

Readable English for numbers, dates, durations and sizes.

- Numbers: `intcomma`, `intword`, `apnumber`, `fractional`, `scientific`
- Sizes: `naturalsize(value, { binary, gnu, format })`
- Dates and durations: `naturalday`, `naturaldate`, `naturaltime`, `naturaldelta`, `precisedelta`

Durations are a number of seconds or an object such as `{ days: 2, seconds: 3633 }`.
Options are camelCase (`minimumUnit`, `suppress`, `format`). Dates use local time.
