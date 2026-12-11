<script setup lang="ts">
import { useId } from 'vue';

import ArtworkCube from './ArtworkCube.vue';
import { ATOMS, BONDS, GRAYS, HEIGHT, OXYGEN, OXYGEN_ATOMS, SPREAD_MS, WIDTH } from './lattice';

/*
 * Laravel Rust's hero artwork: a lattice of iron atoms, shaded charcoal cubes joined by thin bonds, floating on a dark
 * field. On hover oxygen drifts in from the edges and locks into the lattice, and from the top-left corner outward each
 * iron cube it reaches oxidizes: it swells slightly, darkens, and turns dull.
 */
const id = useId();
const grain = `${id}-face-grain`;
const noise = `${id}-noise`;
const grainAmount = 0.6;
</script>

<template>
    <div class="absolute inset-0 bg-[#232321]">
        <div
            class="pointer-events-none absolute inset-0 bg-[radial-gradient(ellipse_at_52%_46%,rgba(255,255,248,0.08)_0%,rgba(0,0,0,0.28)_100%)]"
        />
        <svg
            xmlns="http://www.w3.org/2000/svg"
            aria-hidden="true"
            class="pointer-events-none absolute inset-0 z-10 overflow-hidden opacity-75 mix-blend-overlay"
            width="100%"
            height="100%"
            preserveAspectRatio="none"
        >
            <defs>
                <filter :id="noise">
                    <feTurbulence type="turbulence" baseFrequency="1" numOctaves="1" stitchTiles="stitch" />
                    <feColorMatrix type="matrix" values="0 0 0 0 0  0 0 0 0 0  0 0 0 0 0  0 0 0 0.8 0" />
                </filter>
            </defs>
            <rect width="100%" height="100%" :filter="`url(#${noise})`" />
        </svg>
        <svg
            aria-hidden="true"
            :viewBox="`0 0 ${WIDTH} ${HEIGHT}`"
            preserveAspectRatio="xMidYMid meet"
            class="absolute inset-0 size-full overflow-visible"
        >
            <defs>
                <filter :id="grain" x="0" y="0" width="100%" height="100%" color-interpolation-filters="sRGB">
                    <feTurbulence
                        type="fractalNoise"
                        baseFrequency="0.9"
                        numOctaves="2"
                        stitchTiles="stitch"
                        result="turbulence"
                    />
                    <feColorMatrix
                        in="turbulence"
                        type="matrix"
                        values="0.33 0.33 0.33 0 0  0.33 0.33 0.33 0 0  0.33 0.33 0.33 0 0  0 0 0 0 1"
                        result="noise"
                    />
                    <feComposite
                        in="SourceGraphic"
                        in2="noise"
                        operator="arithmetic"
                        k1="0"
                        k2="1"
                        :k3="grainAmount"
                        :k4="-grainAmount / 2"
                        result="speckled"
                    />
                    <feComposite in="speckled" in2="SourceGraphic" operator="in" />
                </filter>
                <linearGradient :id="`${id}-iron`" x1="0" y1="0" x2="1" y2="1">
                    <stop offset="0" :stop-color="GRAYS[8]" />
                    <stop offset="1" :stop-color="GRAYS[4]" />
                </linearGradient>
                <linearGradient :id="`${id}-oxide`" x1="0" y1="0" x2="1" y2="1">
                    <stop offset="0" :stop-color="GRAYS[4]" />
                    <stop offset="1" :stop-color="GRAYS[1]" />
                </linearGradient>
            </defs>
            <g>
                <line
                    v-for="(bond, index) in BONDS"
                    :key="`bond-${index}`"
                    :x1="bond.from.x"
                    :y1="bond.from.y"
                    :x2="bond.to.x"
                    :y2="bond.to.y"
                    :stroke="bond.from.isBack ? GRAYS[4] : GRAYS[6]"
                    stroke-width="1.25"
                />
                <g v-for="(atom, index) in ATOMS" :key="`atom-${index}`" :opacity="atom.isBack ? 0.55 : 1">
                    <g :filter="`url(#${grain})`">
                        <ArtworkCube
                            :x="atom.x"
                            :y="atom.y"
                            :side="atom.isBack ? 14 : 18"
                            :fills="{ top: GRAYS[9], front: `url(#${id}-iron)`, side: GRAYS[2] }"
                            :highlight="GRAYS[11]"
                        />
                    </g>
                    <g
                        :style="{ transitionDelay: `${atom.wave * SPREAD_MS + 250}ms` }"
                        class="origin-center scale-90 opacity-0 transition-[opacity,scale] duration-500 ease-out [transform-box:fill-box] group-hover:scale-110 group-hover:opacity-100 motion-reduce:transition-none"
                    >
                        <ArtworkCube
                            :x="atom.x"
                            :y="atom.y"
                            :side="atom.isBack ? 14 : 18"
                            :fills="{ top: GRAYS[5], front: `url(#${id}-oxide)`, side: GRAYS[0] }"
                        />
                    </g>
                </g>
                <g
                    v-for="(atom, index) in OXYGEN_ATOMS"
                    :key="`oxygen-${index}`"
                    :style="{
                        '--from-x': `${atom.from[0]}px`,
                        '--from-y': `${atom.from[1]}px`,
                        transitionDelay: `${atom.wave * SPREAD_MS}ms`,
                    }"
                    class="translate-x-(--from-x) translate-y-(--from-y) opacity-0 transition-[translate,opacity] duration-500 ease-out group-hover:translate-x-0 group-hover:translate-y-0 group-hover:opacity-100 motion-reduce:transition-none"
                >
                    <ArtworkCube :x="atom.x" :y="atom.y" :side="7" :fills="OXYGEN" />
                </g>
            </g>
        </svg>
    </div>
</template>
