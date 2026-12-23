<script>
export default { props: { rows: Array } };
</script>

<template>
  <!-- this comment gives the template 2 roots, and Vue draws the 5 ticks as raw HTML -->
  <div class="chart">
    <div v-for="[label, value] in rows" :key="label">
      <span>{{ label }}</span> <b>{{ value }}</b>
    </div>
    <div class="ticks" style="display: flex; gap: 20px">
      <div class="tick" style="width: 20px; height: 10px; background: teal"></div>
      <div class="tick" style="width: 20px; height: 10px; background: teal"></div>
      <div class="tick" style="width: 20px; height: 10px; background: teal"></div>
      <div class="tick" style="width: 20px; height: 10px; background: teal"></div>
      <div class="tick" style="width: 20px; height: 10px; background: teal"></div>
    </div>
  </div>
</template>
