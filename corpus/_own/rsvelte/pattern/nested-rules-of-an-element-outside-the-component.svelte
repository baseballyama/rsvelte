<script>
	import Box from './Box.svelte';
</script>

<Box><span class="x"><i class="y">a</i></span></Box>

<style>
	:global(.box) {
		& > .x {
			color: red;
		}
		& + .x {
			color: red;
		}
		& ~ .x {
			color: red;
		}
		&:hover > .x > .y {
			color: red;
		}
		:is(&) > .x {
			color: red;
		}
		:where(&, .absent) + .x {
			color: red;
		}
		:is(:global(.theme)) > .x {
			color: red;
		}
		& & > .x {
			color: red;
		}
		:global(.theme) & > .x {
			color: red;
		}
		& > .absent {
			color: red;
		}
		&:hover {
			& > .x {
				color: red;
			}
		}
		@media print {
			& > .x {
				color: red;
			}
		}
	}
	:global(.box),
	.absent {
		& > .x {
			color: red;
		}
		& .x {
			color: red;
		}
	}
	:is(:global(.box)) {
		& > .x {
			color: red;
		}
	}
	.absent {
		& > .x {
			color: red;
		}
		:global(.theme) + .x {
			color: red;
		}
	}
</style>
