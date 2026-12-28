{#snippet item()}
	<span class="x">a</span>
{/snippet}

<div class="list">{@render item()}</div>
<p class="local">a</p>
<span class="y">b</span>

<style>
	:global(.box) + .x {
		color: red;
	}
	:global(.box) {
		& ~ .x {
			color: red;
		}
		& + .y {
			color: red;
		}
	}
	:global(.theme).local + .y {
		color: red;
	}
	:global(.theme).list > .x {
		color: red;
	}
</style>
