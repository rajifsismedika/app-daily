export interface TreeTask {
    external_id: string;
    parent_external_id: string | null;
}

export type TaskNode<T extends TreeTask> = T & { _depth: number };

/**
 * Flattens the server's task list into depth-tagged rows, children right below their parent.
 * The server already filtered, sorted and added the ancestors, so nothing is dropped or reordered
 * here; a task whose parent is not in the list becomes a root.
 */
export function flattenTaskTree<T extends TreeTask>(tasks: readonly T[]): TaskNode<T>[] {
    const present = new Set(tasks.map((task) => task.external_id));
    const children = new Map<string, T[]>();
    const roots: T[] = [];

    for (const task of tasks) {
        const parent = task.parent_external_id;
        if (parent && parent !== task.external_id && present.has(parent)) {
            children.set(parent, [...(children.get(parent) ?? []), task]);
        } else {
            roots.push(task);
        }
    }

    const rows: TaskNode<T>[] = [];
    const visited = new Set<string>();
    const walk = (task: T, depth: number) => {
        if (visited.has(task.external_id)) return;
        visited.add(task.external_id);
        rows.push({ ...task, _depth: depth });
        (children.get(task.external_id) ?? []).forEach((child) => walk(child, depth + 1));
    };
    roots.forEach((root) => walk(root, 0));

    return rows;
}
