<div class="a"></div>
<div class="b"></div>
<div class="c"></div>
<div class="d"></div>

<style>
  .a:has(:global(.x)) {
    opacity: 1;
  }
  .b:has(> :global(.x)) {
    opacity: 1;
  }
  .c:has(+ :global(.x), .y) {
    opacity: 1;
  }
  .d:has(.y :global(.x)) {
    opacity: 1;
  }
</style>
