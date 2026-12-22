<script>
  let xs = $state([1]);
</script>

{#each xs as x}
  {x}
{:else} {/each}
