<section class="s">
	<div class="a"><p class="b">x</p></div>
</section>
<ul class="g"><li class="h">x</li><b class="c">y</b><em class="d">z</em></ul>

<style>
	.b:is(.f .b:not(.x .y)) {
		color: red;
	}

	.c:where(.f :has(+ .d)) {
		color: green;
	}
</style>
