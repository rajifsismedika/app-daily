# Inertia + Vue 3 Patterns for This Project

Reusable frontend patterns from feature slices. The Rust side (`inertia::render`, props) is unchanged — these are the Vue-specific conventions.

## 1. Persist UI state in localStorage

**Pattern:** Initialize a reactive `Set` from `localStorage` on load, save on every mutation.

```ts
const STORAGE_KEY = 'feature_selection_key';
const saved = localStorage.getItem(STORAGE_KEY);
const selectedItems = reactive(new Set<string>(saved ? JSON.parse(saved) : []));

function saveSelection() {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(Array.from(selectedItems)));
}

function toggleSelect(id: string, checked: boolean) {
    if (checked) selectedItems.add(id);
    else selectedItems.delete(id);
    saveSelection();
}
```

**Use cases:** Batch action checkboxes, filter presets, sidebar collapse state, table column visibility.

## 2. "Selected first" computed sort

**Pattern:** Stable sort that puts checked/selected items first, preserving original order within each group.

```ts
const sortedItems = computed(() => {
    return [...props.items].sort((a, b) => {
        const aSel = selectedItems.has(a.id);
        const bSel = selectedItems.has(b.id);
        if (aSel && !bSel) return -1;
        if (!aSel && bSel) return 1;
        return 0; // stable: keeps original relative order
    });
});

// In template: v-for="item in sortedItems"
```

**Why:** Checked items stay visible at top during batch operations; unchecking returns to natural position.

## 3. Backend enrichment → Frontend interface sync

**Rule:** When the handler enriches objects with computed fields (e.g. `assignee_name`, `taken_by_name`), the Vue page's TypeScript interface **must** declare those fields, and the template **must** use them instead of raw IDs.

```ts
// Backend returns enriched object:
json!({
    "id": task.id,
    "taken_by_user_id": task.taken_by_user_id,
    "assignee_name": resolved_name, // NEW
    "taken_by_name": taken_name,    // NEW
})

// Frontend interface MUST match:
interface TaskRow {
    id: number;
    taken_by_user_id: string | null;
    assignee_name: string;          // NEW
    taken_by_name: string | null;   // NEW
}

// Template uses enriched field:
{{ task.assignee_name || 'Unassigned' }}
```

**Why:** Single source of truth for display logic; filtering/sorting still works on original ID fields.

## 4. Reactive Set for multi-select

**Pattern:** Use `reactive(new Set<string>())` for selections — O(1) add/delete/has, easy iteration.

```ts
const selectedProducts = reactive(new Set<string>());
const hasSelection = computed(() => selectedProducts.size > 0);

function toggleSelectAll(checked: boolean) {
    if (checked) props.products.forEach(p => selectedProducts.add(p.product_code));
    else selectedProducts.clear();
    saveSelection();
}
```

## 5. Inertia form pattern for row actions

**Pattern:** `router.post(url, data, { preserveScroll: true })` for one-off actions (toggle, sync, delete). Handlers return `Redirect::back()`.

```ts
function sync(productCode: string) {
    router.post('/products/sync', { product_code: productCode }, { preserveScroll: true });
}
```

**Avoid:** `useForm` + `setData` + `post()` in same handler — `setData` is async, so `post` sends stale values.

## 6. Chip + popover filter bar (TaskFilterBar.vue pattern)

**Capabilities to port (not pixels):**
- Produk: search by code/name, checkbox list, Pilih semua/Kosongkan, badge count
- Status: coloured badges as checkboxes, DELETED unchecked by default, __all__ shortcut
- Assignee: names from `/api/employees` with `taskmgr_user_id` sub-label; raw IDs at bottom with badge
- Tanggal: dari/sampai + Terapkan/Hapus, validation dari <= sampai
- Sort: dropdown (reported newest first, status workflow order)
- Ringkasan aktif + Reset below chips
- Server-side only: every change → `router.get(baseUrl, params, {preserveState, preserveScroll, replace})`
- Multi-value = comma-separated (`?product=A,B&status=X,Y`). Repeated params lose all but last.
- Per-product page reuses same component with `mode="local"` + `locked-product`

## 7. Page titles set server-side

**Rule:** Use `head::merge(Head::new().title(...))` in the handler, NOT a `<Head>` component in the client.

```rust
head::merge(Head::new().title("Task"));
```

## 8. TypeScript types for shared props

**Location:** `resources/js/types/inertia.d.ts` augmenting `InertiaConfig.sharedPageProps`.

```ts
import type User from '@/types/user';

declare module '@inertiajs/vue3' {
    interface PageProps {
        auth: { user: User | null; can: { roles: string[] } } | null;
        // add your shared props here
    }
}
```

Copy shape from a sibling page that already reads the prop — never assume Laravel PHP shape.

## 9. Vue-tsc configuration

- `npm run types:check` → `vue-tsc --noEmit`
- `vp check` needs `types/vue-shims.d.ts` for `.vue` imports from `.ts`
- `@inertiajs/vite` and `@inertiajs/vue3` must be same version; duplicate `@inertiajs/core` breaks `InertiaConfig` augmentation
- Check `npm ls @inertiajs/core` if props type shows `{}`

## 10. Dev server

- `npm run dev` uses nodemon for Rust (full restart on `.rs` changes) + Vite HMR for frontend only
- Build: `npm run build` (vp build)
- Lint/format: `npm run check` (vp check)

## 11. Hierarchical tree rendering (parent/child tasks)

**Pattern:** Backend returns flat list with `parent_external_id`; frontend builds tree, flattens with depth for rendering.

```ts
// 1. Build map with empty children arrays
const taskMap = computed(() => {
    const map: Record<string, TaskRow> = {};
    props.tasks.forEach(task => {
        map[task.external_id] = { ...task, children: [] };
    });
    return map;
});

// 2. Build tree: attach children to parents, collect roots
const taskTree = computed(() => {
    if (!props.tasks.length) return [];
    const map = taskMap.value;
    const roots: TaskRow[] = [];
    Object.values(map).forEach(task => {
        if (task.parent_external_id && map[task.parent_external_id]) {
            map[task.parent_external_id].children!.push(task);
        } else {
            roots.push(task);
        }
    });
    // Sort roots (e.g. newest first)
    roots.sort((a, b) => new Date(b.created_at).getTime() - new Date(a.created_at).getTime());
    return roots;
});

// 3. Flatten with depth for table rendering
const flatTaskTree = computed(() => {
    const result: TaskRow[] = [];
    const traverse = (node: TaskRow, depth: number) => {
        result.push({ ...node, _depth: depth });
        if (node.children && node.children.length) {
            node.children.forEach(c => traverse(c, depth + 1));
        }
    };
    taskTree.value.forEach(t => traverse(t, 0));
    return result;
});
```

**Template rendering with indentation:**
```vue
<tr v-for="task in flatTaskTree" :key="task.id">
    <td :style="{ paddingLeft: `${(task._depth || 0) * 16 + 8}px` }">
        <span v-if="task._depth && task._depth > 0" class="tree-branch mr-1">↳ </span>
        {{ task.title }}
    </td>
    <td v-if="task.parent_external_id">
        <button @click.stop="openParent(task.parent_external_id)">
            ↳ {{ task.parent_external_id }}
        </button>
    </td>
</tr>
```

**`openParent` implementation — use `taskMap`, not `props.tasks.find()`:**
```ts
const taskMap = computed(() => {
    const map: Record<string, TaskRow> = {};
    props.tasks.forEach(task => {
        map[task.external_id] = { ...task, children: [] };
    });
    return map;
});

function openParent(externalId: string | null | undefined) {
    if (!externalId) return;
    // Use taskMap which includes ALL tasks (not filtered by tree structure)
    const parent = taskMap.value[externalId];
    if (parent) selectedTask.value = parent;
}
```

**Why:** The parent task might not be in `props.tasks` roots (could be filtered by tree structure), but it's always in `taskMap` which is built from the full flat list. Using `props.tasks.find()` would fail for parents that are deep in the tree.

**Why:** No pagination needed for task lists; tree structure stays intact; children always render under parent with visual hierarchy; parent link column lets users navigate up.

**Backend change:** Remove pagination — return all filtered tasks (`get()` instead of `paginate(PAGE_SIZE)`). This simplifies the handler and matches the reference app (task-mgr-mgr).

## 12. TaskFilterBar in local mode (client-side filtering)

**Use case:** Product-specific task page (`Products/Tasks.vue`) where the server returns ALL tasks for that product, and filtering happens entirely in the browser with tree awareness.

**Do NOT use local mode on the cross-product list** (`/tasks`, `Tasks/Index.vue`). That page filters server-side through the query string so URLs stay bookmarkable, and its feature tests assert the filtered result set. Moving it to client-side filtering turns those tests red and makes the server ship the whole table on every visit. For tree-container semantics on a server-filtered list, keep filtering on the server and add parent inclusion there — see SKILL.md "Hierarchical tree rendering".

**Handler returns all tasks** (no server-side filtering except product scope):
```rust
let tasks = TaskCache::query()
    .filter(TaskCache::product_code.eq(product_code))
    .order_by(TaskCache::created_at.desc())
    .get()
    .await?;
```

**Component usage:**
```vue
<TaskFilterBar
    :filters="filterState"
    :options="options"
    base-url="/tasks"
    mode="local"
    @change="onFilterChange"
/>
```

**Sync local reactive refs from event:**
```ts
function onFilterChange(state: TaskFilterState) {
    filterProducts.value = state.product || [];
    filterStatuses.value = state.status || [];
    filterAssignees.value = state.assignee || [];
    filterSearch.value = state.q || '';
    filterReportedFrom.value = state.dates?.reported?.from || null;
    filterReportedTo.value = state.dates?.reported?.to || null;
    filterSort.value = state.sort || 'reported';
}
```

**Column matchers (Excel-style, own values only):**
```ts
function matchesColumn(task: TaskRow): boolean {
    return matchesProduct(task)
        && matchesStatus(task)
        && matchesAssignee(task)
        && matchesSearchText(task)
        && matchesDateRange(task);
}
```

**Tree-aware filtering (Excel-style):**
```ts
const collectVisible = (node: TaskRow): boolean => {
    if (!node.children) return matchesColumn(node);
    node.children = node.children.filter(collectVisible);
    return matchesColumn(node) || node.children.length > 0;
};

const visibleRoots = roots.filter(collectVisible);
```

**Why:** Client-side filtering preserves the full tree so parents of matching children stay visible as containers. The server only scopes by product; all other filters (status, assignee, search, date) are applied in the browser with tree awareness. This is acceptable only because one product's task list is bounded and the page already holds it in memory — it is not a general substitute for the server-side query-string filtering used elsewhere.
