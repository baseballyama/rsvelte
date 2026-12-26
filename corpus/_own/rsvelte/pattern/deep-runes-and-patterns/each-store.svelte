<script>
import { w } from './x';
</script>
{#each $w as { a = 1, b: [c] = [] }}{a}{c}{/each}