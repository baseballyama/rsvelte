<script>
let { m, o } = $props();
const t = true, f = false, e = '';
let s = $state(false);
</script>
<audio src="x" autoplay></audio>
<audio src="x" autoplay muted></audio>
<audio src="x" autoplay muted=""></audio>
<audio src="x" autoplay=""></audio>
<audio src="x" autoplay={true}></audio>
<audio src="x" autoplay={false}></audio>
<audio src="x" autoplay={f}></audio>
<audio src="x" autoplay={e}></audio>
<audio src="x" autoplay="{t}"></audio>
<audio src="x" autoplay={m}></audio>
<audio src="x" autoplay muted={m}></audio>
<audio src="x" autoplay muted={false}></audio>
<audio src="x" autoplay muted={e}></audio>
<audio src="x" autoplay {...o}></audio>
<audio src="x" autoplay bind:muted={s}></audio>
<audio src="x" AutoPlay></audio>
<audio src="x" autoplay MUTED=""></audio>
<audio src="x" autoplay="a{m}"></audio>
<audio src="x" autoplay muted="a{m}"></audio>
<audio src="x" autoplay muted="false"></audio>
<audio src="x" autoplay aria-hidden="true"></audio>
<video src="x" autoplay></video>
<video src="x" autoplay muted></video>
<video src="x" autoplay muted=""></video>
<video src="x" autoplay=""></video>
<video src="x" autoplay={true}></video>
<video src="x" autoplay={false}></video>
<video src="x" autoplay={f}></video>
<video src="x" autoplay={e}></video>
<video src="x" autoplay="{t}"></video>
<video src="x" autoplay={m}></video>
<video src="x" autoplay muted={m}></video>
<video src="x" autoplay muted={false}></video>
<video src="x" autoplay muted={e}></video>
<video src="x" autoplay {...o}></video>
<video src="x" autoplay bind:muted={s}></video>
<video src="x" AutoPlay></video>
<video src="x" autoplay MUTED=""></video>
<video src="x" autoplay="a{m}"></video>
<video src="x" autoplay muted="a{m}"></video>
<video src="x" autoplay muted="false"></video>
<video src="x" autoplay aria-hidden="true"></video><button onclick={() => s = true}></button>