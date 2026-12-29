# ProjectMind v1 contract
JSON, UTF-8. Prefix /api. Errors non-2xx {"error":"..."}. IDs opaque UUID strings. timestamps ISO 8601. GET lists return direct arrays. Mutations return objects. Bearer token via Authorization. Sessions store in sessionStorage. Passwords require at least 8 Unicode characters and at most 512 UTF-8 bytes.
- GET /status -> {initialized:bool}
- POST /setup {secret,username,password} (one time setup secret) or POST /login {username,password} -> {token:string}
- POST /logout {} -> {}
- GET /me -> {username,admin:bool,projects:[{id,name,role}]} role "maintainer","contributor","reader" or "none" (only admin can see name of non-member projects)
- POST /users {username,password} admin provisions a user -> {}
- POST /projects {name} admin -> {id,name,role}
- GET /settings/chat (admin session only) -> {base_url,model,projects:UUID[],has_key:bool,managed:bool}. A managed deployment is read-only.
- POST /settings/chat/models (admin session only, editable deployments) {base_url,key?:string} -> {models:string[]}. Fetches GET {base_url}/models without saving changes. Omit the key to reuse the stored key for the same address. Pass an empty string for anonymous discovery. Upstream failures return 502.
- POST /settings/chat (admin session only) {base_url,model,projects:UUID[],key?:string} -> {saved:true}. Omit key to retain it, send an empty string to clear. Changing the endpoint requires replacing or clearing an existing key. Empty projects disables Q&A.

Below prefix /api/projects/{pid}. Session or single-project bearer token. Agent tokens allow search, project-enabled Q&A, records GET, versions GET and optional records POST.
- GET /members -> [{username,role}] maintainer
- POST /members {username,role} role none to remove -> {} (admin may also self-join)
- GET /tokens -> [{id,name,write:bool}] personal
- POST /tokens {name,write:bool} -> {id,token}
- DELETE /tokens/{id} -> {}
- POST /records {text:string,source?:string} -> Record {id,text,source,author,created_at}. Source free label default "手动记录". Preserve text exactly.
- GET /records/{id} -> Record
- GET /search?q=... -> {records:Record[],versions:Version[],chat_enabled:boolean} more:boolean included for pagination. offset=N applies independently to both lists (page size 50), state=pending returns only pending versions. q optional, empty most recent. Optional mode=keyword|semantic|hybrid, see [search](search.md). Response adds search_mode (actual mode), semantic_status (disabled|indexing|ready|unavailable). Includes active and pending only. Search matches title, body or original.
- POST /ask {question:string} -> {answer:string,evidence:Record[]}. Available only to members and their scoped tokens when the project is explicitly enabled. The question is limited to 512 UTF-8 bytes. The API returns 403 if disabled or forbidden, 409 if a supplied rule changed or a supplied standalone note became linked during inference, 422 without usable evidence and 502 for an invalid or unavailable model response. Evidence always includes the full original `text`. If the model received an excerpt, `excerpt_start` (inclusive) and `excerpt_end` (exclusive) are zero-based Unicode scalar offsets into that text. See [configuration](chat.md).
- Version {id,title,body,state,author,created_at,evidence:Record[]} state active|pending|superseded|rejected. Title is rule key within project.
- GET /versions?title=... -> Version[] history incl superseded and rejected, exact title
- POST /versions {title,body,record_ids:string[],publish:bool} -> Version. publish true maintainer only, new title only. Corrections same title as active submit pending then decide.
- POST /versions/{id}/decision -> {}. Maintainer only. Send one of the following JSON bodies.
  - `{"action":"approve","expected_active_id":null}` if there was no active version when reviewed. Otherwise pass the UUID of the active version the reviewer saw for this title. Omitting the field returns 422. On 409, reload the history and review the new comparison before resubmitting.
  - `{"action":"reject"}` leaves the current active version in place.
  - `{"action":"split","title":"New title"}` publishes under a different title.
- Web hash #/projects/{pid}/records/{id} navigates directly to source with authorization.

## Team administration

All paths below include the API prefix. Account operations require an administrator session.

- `GET /api/users` lists `id`, `username`, `admin` and `disabled`. `POST /api/users/{id}` takes `{"action":"reset","password":"…"}`, `{"action":"disable"}` or `{"action":"enable"}`. Reset and disable revoke all credentials.
- `POST /api/settings/chat/test` takes `{base_url,model,key?}` and returns `{ok:true,elapsed_ms}`. A managed instance accepts only its configured URL/model and no key override. Uses synthetic evidence and does not save settings.
- `GET /api/audit` lists account events. `GET /api/projects/{pid}/audit` lists project events for maintainer sessions only. Both accept optional `actor` (exact username) and `offset` and return `{entries:[{actor,event,created_at}],more}` with 50 entries per page.

## Project documents

Paths below are relative to `/api/projects/{pid}`.

- `POST /import` requires a contributor or maintainer session. Send `{"documents":[{"source":"notes.md","text":"…","category":"Product"}]}`. The browser extracts text before submission. Limit 20 documents, 1 MiB UTF-8 combined and 140 characters per source. Returns the document count in `documents` and an ordered array of record IDs in `records`. All writes are atomic.
- Records include nullable `category` (up to 40 characters). It is optional on import and capture. `POST /records/{id}/category` accepts `{"category":null}` to clear or a string to set it. Maintainers only.
- `GET /categories` lists distinct project categories. `GET /search?category=...` filters records and rules citing at least one matching record before pagination in all search modes.
- `GET /conflicts?title=...` returns up to ten active or pending versions with the same title, including only title, state and body. A pending Version has `conflict:true` when another active or pending version has that title and a different body.
