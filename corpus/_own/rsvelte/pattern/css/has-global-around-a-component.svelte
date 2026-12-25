<script>
  import X from "./X.svelte";
</script>

<div class="a"><X /></div>

<style>
  .a:has(:global(.b)) {
    opacity: 1;
  }
</style>
