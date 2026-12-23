<script lang="ts">
	import { onMount } from 'svelte';

	let { theme = 'dark' }: { theme?: 'dark' | 'light' } = $props();

	let containerEl = $state<HTMLDivElement | null>(null);
	let canvasEl = $state<HTMLCanvasElement | null>(null);
	let redrawStatic: (() => void) | null = null;

	$effect(() => {
		const _currentTheme = theme;
		if (_currentTheme && redrawStatic) {
			redrawStatic();
		}
	});

	function smoothstep(edge0: number, edge1: number, x: number): number {
		const t = Math.max(0, Math.min(1, (x - edge0) / (edge1 - edge0)));
		return t * t * (3 - 2 * t);
	}

	function createParticleSprite(rgb: string): HTMLCanvasElement {
		const size = 32;
		const off = document.createElement('canvas');
		off.width = size;
		off.height = size;
		const c = off.getContext('2d');
		if (!c) return off;

		const half = size / 2;
		const grad = c.createRadialGradient(half, half, 0, half, half, half);
		grad.addColorStop(0, `rgba(${rgb}, 1)`);
		grad.addColorStop(0.35, `rgba(${rgb}, 0.9)`);
		grad.addColorStop(0.65, `rgba(${rgb}, 0.28)`);
		grad.addColorStop(1, `rgba(${rgb}, 0)`);

		c.fillStyle = grad;
		c.fillRect(0, 0, size, size);
		return off;
	}

	onMount(() => {
		const canvas = canvasEl;
		const container = containerEl;
		if (!canvas || !container) return;

		const ctx = canvas.getContext('2d', { alpha: true });
		if (!ctx) return;

		const reducedMotionQuery = window.matchMedia('(prefers-reduced-motion: reduce)');
		let reducedMotion = reducedMotionQuery.matches;

		let width = 0;
		let height = 0;
		let dpr = 1;

		let currentSpriteTheme: 'dark' | 'light' = theme;
		let dotSprite: HTMLCanvasElement;

		function buildSprite(activeTheme: 'dark' | 'light') {
			currentSpriteTheme = activeTheme;
			const rgb = activeTheme === 'dark' ? '245, 247, 252' : '22, 26, 36';
			dotSprite = createParticleSprite(rgb);
		}
		buildSprite(theme);

		// Dense 3D particle wave mesh spanning full widescreen width and flowing to the bottom edge
		const COLS = 170;
		const ROWS = 105;
		const X_MIN = -6.8;
		const X_MAX = 6.8;
		const Z_MIN = 0.85;
		const Z_MAX = 6.8;

		const gridX = new Float32Array(COLS);
		for (let i = 0; i < COLS; i++) {
			gridX[i] = X_MIN + (i / (COLS - 1)) * (X_MAX - X_MIN);
		}

		const gridZ = new Float32Array(ROWS);
		for (let j = 0; j < ROWS; j++) {
			// Denser foreground spacing so lower-viewport waves stay velvety and cohesive to the bottom
			const u = j / (ROWS - 1);
			gridZ[j] = Z_MIN + Math.pow(u, 1.32) * (Z_MAX - Z_MIN);
		}

		// Subtle damped pointer parallax
		let targetMouseX = 0;
		let targetMouseY = 0;
		let mouseX = 0;
		let mouseY = 0;

		function handlePointerMove(e: PointerEvent) {
			if (reducedMotion || width === 0 || height === 0) return;
			targetMouseX = (e.clientX / width - 0.5) * 2;
			targetMouseY = (e.clientY / height - 0.5) * 2;
		}

		function resize() {
			if (!canvas || !container) return;
			const rect = container.getBoundingClientRect();
			width = Math.max(1, Math.floor(rect.width));
			height = Math.max(1, Math.floor(rect.height));
			dpr = Math.min(window.devicePixelRatio || 1, 2);
			canvas.width = Math.floor(width * dpr);
			canvas.height = Math.floor(height * dpr);
			canvas.style.width = `${width}px`;
			canvas.style.height = `${height}px`;
			ctx?.setTransform(dpr, 0, 0, dpr, 0, 0);
			if (reducedMotion) {
				renderFrame(0);
			}
		}

		function renderFrame(t: number) {
			if (!ctx || width === 0 || height === 0) return;

			if (currentSpriteTheme !== theme) {
				buildSprite(theme);
			}

			mouseX += (targetMouseX - mouseX) * 0.04;
			mouseY += (targetMouseY - mouseY) * 0.04;

			ctx.clearRect(0, 0, width, height);

			const isDark = theme === 'dark';
			// Elevated downward-looking camera: top ~25% stays calm black, waves sweep from mid-upper down to 100% bottom edge
			const focal = Math.min(width * 0.62, height * 0.9);
			const centerX = width * 0.5;
			const horizonY = height * 0.44 + mouseY * 14;
			const camY = 1.68 - mouseY * 0.05;
			const camShiftX = mouseX * 0.16;
			const pitch = 0.28;
			const cosP = Math.cos(pitch);
			const sinP = Math.sin(pitch);

			// Smooth continuous optical depth-of-field centered on midground crests
			const focalDepth = 2.8;

			for (let j = ROWS - 1; j >= 0; j--) {
				const wz = gridZ[j];

				// Smooth cubic fade at very near clip plane and distant horizon
				const nearFade = smoothstep(Z_MIN, Z_MIN + 0.5, wz);
				const farFade = 1 - smoothstep(4.2, Z_MAX, wz);
				const depthFade = nearFade * farFade;
				if (depthFade < 0.015) continue;

				const defocus = Math.abs(wz - focalDepth);
				const bokehScale = 1 + Math.min(1.45, defocus * 0.26);
				const bokehDim =
					wz < focalDepth
						? 1 / (1 + (focalDepth - wz) * 0.14)
						: 1 / (1 + (wz - focalDepth) * 0.22);

				for (let i = 0; i < COLS; i++) {
					const wx = gridX[i];

					// Layered undulating mountain-wave harmonics + broad sculpted ridges (always below camY)
					const w1 = Math.sin(wx * 0.78 + wz * 0.46 - t * 0.34) * 0.32;
					const w2 = Math.cos(wx * 0.48 - wz * 0.78 + t * 0.25) * 0.24;
					const w3 = Math.sin(wx * 1.45 + wz * 1.15 + t * 0.42) * 0.09;
					const w4 = Math.cos(wx * 2.35 - wz * 1.7 - t * 0.32) * 0.035;

					const dxL = wx + 2.1;
					const dzL = wz - 3.2;
					const hillLeft = Math.exp(-(dxL * dxL * 0.11 + dzL * dzL * 0.12)) * 0.32;

					const dxR = wx - 2.3;
					const dzR = wz - 4.1;
					const hillRight = Math.exp(-(dxR * dxR * 0.1 + dzR * dzR * 0.1)) * 0.38;

					const wy = w1 + w2 + w3 + w4 + hillLeft + hillRight;

					const rx = wx - camShiftX;
					const dy = wy - camY;
					// Downward camera pitch rotation: far points sit higher near horizon, near foreground flows down to bottom edge
					const rotY = dy * cosP + wz * sinP;
					const rotZ = -dy * sinP + wz * cosP;

					if (rotZ <= 0.3) continue;

					const invZ = focal / rotZ;
					const sx = centerX + rx * invZ;
					if (sx < -20 || sx > width + 20) continue;

					const sy = horizonY - rotY * invZ;
					if (sy < -20 || sy > height + 20) continue;

					const edgeFadeX = 1 - smoothstep(5.4, 6.75, Math.abs(wx));
					const ridgeNorm = smoothstep(-0.62, 0.85, wy);
					const slopeLight = 0.26 + 0.74 * ridgeNorm;

					const alpha =
						slopeLight * depthFade * bokehDim * edgeFadeX * (isDark ? 0.94 : 0.52);
					if (alpha < 0.02) continue;

					const perspectiveRadius = (1.1 + ridgeNorm * 0.5) * Math.min(2.3, 2.65 / rotZ);
					const drawSize = Math.max(2.0, Math.min(9.5, perspectiveRadius * 2.05 * bokehScale));
					const halfDraw = drawSize * 0.5;

					ctx.globalAlpha = Math.min(1, alpha);
					ctx.drawImage(dotSprite, sx - halfDraw, sy - halfDraw, drawSize, drawSize);
				}
			}

			ctx.globalAlpha = 1;
		}

		let rafId = 0;
		let startTime = performance.now();
		let isRunning = false;

		function loop(now: number) {
			if (!isRunning) return;
			const elapsedSec = (now - startTime) * 0.001;
			renderFrame(elapsedSec);
			rafId = requestAnimationFrame(loop);
		}

		function start() {
			if (reducedMotion || document.hidden || isRunning) return;
			isRunning = true;
			rafId = requestAnimationFrame(loop);
		}

		function stop() {
			isRunning = false;
			if (rafId) {
				cancelAnimationFrame(rafId);
				rafId = 0;
			}
		}

		function handleVisibilityChange() {
			if (document.hidden) {
				stop();
			} else {
				startTime = performance.now();
				start();
			}
		}

		function handleReducedMotionChange(e: MediaQueryListEvent) {
			reducedMotion = e.matches;
			if (reducedMotion) {
				stop();
				renderFrame(0);
			} else {
				start();
			}
		}

		const ro = new ResizeObserver(() => resize());
		ro.observe(container);

		window.addEventListener('pointermove', handlePointerMove, { passive: true });
		document.addEventListener('visibilitychange', handleVisibilityChange);
		reducedMotionQuery.addEventListener('change', handleReducedMotionChange);

		redrawStatic = () => {
			if (reducedMotion) {
				renderFrame(0);
			}
		};

		resize();
		if (reducedMotion) {
			renderFrame(0);
		} else {
			start();
		}

		return () => {
			redrawStatic = null;
			stop();
			ro.disconnect();
			window.removeEventListener('pointermove', handlePointerMove);
			document.removeEventListener('visibilitychange', handleVisibilityChange);
			reducedMotionQuery.removeEventListener('change', handleReducedMotionChange);
		};
	});
</script>

<div
	bind:this={containerEl}
	class={`pointer-events-none absolute inset-0 z-0 overflow-hidden select-none transition-colors duration-300 ${
		theme === 'dark' ? 'bg-[#030305]' : 'bg-[#F7F8FA]'
	}`}
	aria-hidden="true"
>
	<canvas bind:this={canvasEl} class="block h-full w-full"></canvas>

	<!-- Top & bottom atmospheric edge fades matching deep black studio horizon -->
	<div
		class="absolute inset-x-0 top-0 h-28"
		style={theme === 'dark'
			? 'background: linear-gradient(180deg, #030305 0%, rgba(3, 3, 5, 0.5) 45%, rgba(3, 3, 5, 0) 100%);'
			: 'background: linear-gradient(180deg, #F7F8FA 0%, rgba(247, 248, 250, 0.5) 45%, rgba(247, 248, 250, 0) 100%);'}
	></div>
	<div
		class="absolute inset-x-0 bottom-0 h-10"
		style={theme === 'dark'
			? 'background: linear-gradient(0deg, rgba(3, 3, 5, 0.55) 0%, rgba(3, 3, 5, 0) 100%);'
			: 'background: linear-gradient(0deg, rgba(247, 248, 250, 0.5) 0%, rgba(247, 248, 250, 0) 100%);'}
	></div>

	<!-- Subtle centered contrast scrim behind QORI wordmark and search bar (WCAG AA) -->
	<div
		class="absolute inset-0"
		style={theme === 'dark'
			? 'background: radial-gradient(ellipse 52% 38% at 50% 48%, rgba(3, 3, 5, 0.52) 0%, rgba(3, 3, 5, 0.18) 55%, rgba(3, 3, 5, 0) 100%);'
			: 'background: radial-gradient(ellipse 52% 38% at 50% 48%, rgba(247, 248, 250, 0.62) 0%, rgba(247, 248, 250, 0.22) 55%, rgba(247, 248, 250, 0) 100%);'}
	></div>
</div>
