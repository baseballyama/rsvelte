<span aria-hidden="true"></span>

<style>
	span {
		display: inline-block;
		width: 0.7em;
		height: 0.7em;
		border: 2px solid var(--line);
		border-top-color: var(--accent);
		border-radius: 50%;
		animation: turn 0.8s linear infinite;
	}

	@keyframes turn {
		to {
			rotate: 1turn;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		span {
			animation-duration: 4s;
		}
	}
</style>
