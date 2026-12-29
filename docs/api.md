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
- POST /ask {question:string} -> {answer:string,evidence:Record[]}. Available only to members and their scoped tokens when the project is explicitly enabled. The question is limited to 512 UTF-8 bytes. The API returns 403 if disabled or forbidden, 409 if the rule changed during inference, 422 without usable evidence and 502 for an invalid or unavailable model response. Evidence always includes the full original `text`. If the model received an excerpt, `excerpt_start` (inclusive) and `excerpt_end` (exclusive) are zero-based Unicode scalar offsets into that text. See [configuration](chat.md).
- Version {id,title,body,state,author,created_at,evidence:Record[]} state active|pending|superseded|rejected. Title is rule key within project.
- GET /versions?title=... -> Version[] history incl superseded and rejected, exact title
- POST /versions {title,body,record_ids:string[],publish:bool} -> Version. publish true maintainer only, new title only. Corrections same title as active submit pending then decide.
- POST /versions/{id}/decision -> {}. Maintainer only. Send one of the following JSON bodies.
  - `{"action":"approve","expected_active_id":null}` if there was no active version when reviewed. Otherwise pass the UUID of the active version the reviewer saw for this title. Omitting the field returns 422. On 409, reload the history and review the new comparison before resubmitting.
  - `{"action":"reject"}` leaves the current active version in place.
  - `{"action":"split","title":"New title"}` publishes under a different title.
- Web hash #/projects/{pid}/records/{id} navigates directly to source with authorization.
