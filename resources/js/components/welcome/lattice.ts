export type Point = [number, number];

/** The dark sand grays from Laravel's palette, darkest first. */
export const GRAYS = [
    '#111110',
    '#191918',
    '#222221',
    '#2a2a28',
    '#31312e',
    '#3b3a37',
    '#494844',
    '#62605b',
    '#6f6d66',
    '#7c7b74',
    '#b5b3ad',
    '#eeeeec',
] as const;

export const WIDTH = 400;
export const HEIGHT = 216;

export const OXYGEN = { top: GRAYS[11], front: GRAYS[10], side: GRAYS[8] };

const LATTICE = { left: 71, top: 72, step: 48, rowStep: 44, columns: 6, rows: 3 };

/** How far the lattice's back layer sits from its front: right and up. */
const LATTICE_DEPTH: Point = [18, -14];

/** How long the oxidation takes to spread one atom further from the top-left corner. */
export const SPREAD_MS = 110;

export const ATOMS = [true, false].flatMap((isBack) =>
    Array.from({ length: LATTICE.columns * LATTICE.rows }, (_, index) => {
        const column = index % LATTICE.columns;
        const row = Math.floor(index / LATTICE.columns);
        const [dx, dy] = isBack ? LATTICE_DEPTH : [0, 0];

        return {
            isBack,
            column,
            row,
            x: LATTICE.left + column * LATTICE.step + dx,
            y: LATTICE.top + row * LATTICE.rowStep + dy,
            wave: column + row + (isBack ? 1 : 0),
        };
    }),
);

export const BONDS = ATOMS.flatMap((atom) => {
    const neighbours = ATOMS.filter(
        (other) =>
            other.isBack === atom.isBack &&
            ((other.column === atom.column + 1 && other.row === atom.row) ||
                (other.row === atom.row + 1 && other.column === atom.column)),
    );
    const behind = atom.isBack
        ? []
        : ATOMS.filter((other) => other.isBack && other.column === atom.column && other.row === atom.row);

    return [...neighbours, ...behind].map((other) => ({ from: atom, to: other }));
});

export const OXYGEN_ATOMS = Array.from({ length: (LATTICE.columns - 1) * (LATTICE.rows - 1) }, (_, index) => {
    const column = index % (LATTICE.columns - 1);
    const row = Math.floor(index / (LATTICE.columns - 1));
    const x = LATTICE.left + (column + 0.5) * LATTICE.step;
    const y = LATTICE.top + (row + 0.5) * LATTICE.rowStep;

    return { column, x, y, from: [x < WIDTH / 2 ? -140 : 140, row === 0 ? -60 : 60] as Point, wave: column + row };
});

const CUBE_DEPTH: Point = [0.45, -0.35];

export function cubeFaces(x: number, y: number, side: number) {
    const half = side / 2;
    const [dx, dy] = [CUBE_DEPTH[0] * side, CUBE_DEPTH[1] * side];
    const left = x - half;
    const right = x + half;
    const top = y - half;
    const bottom = y + half;
    const toPoints = (...corners: Point[]) => corners.map(([cx, cy]) => `${cx},${cy}`).join(' ');

    return {
        ridge: toPoints([left, top], [right, top], [right + dx, top + dy]),
        front: toPoints([left, top], [right, top], [right, bottom], [left, bottom]),
        top: toPoints([left, top], [left + dx, top + dy], [right + dx, top + dy], [right, top]),
        side: toPoints([right, top], [right + dx, top + dy], [right + dx, bottom + dy], [right, bottom]),
    };
}
