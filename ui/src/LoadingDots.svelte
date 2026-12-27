<script lang="ts">
  // Trois points qui bougent au milieu de la fenêtre, pendant qu'un fichier se lit.
  import { fade } from 'svelte/transition';
</script>

<!-- Le panneau Couches l'annonce déjà en toutes lettres. -->
<div aria-hidden="true" transition:fade={{ duration: 150 }}>
  <i></i><i></i><i></i>
</div>

<style>
  div {
    position: fixed;
    inset: 0;
    display: flex;
    gap: 14px;
    width: fit-content;
    height: fit-content;
    margin: auto;
    pointer-events: none;
  }

  i {
    width: 16px;
    height: 16px;
    border: 2px solid var(--couleur-surface);
    border-radius: 50%;
    background: var(--couleur-accent-texte);
    animation: hop 1s ease-in-out infinite;
  }

  i:nth-child(2) {
    animation-delay: 140ms;
  }

  i:nth-child(3) {
    animation-delay: 280ms;
  }

  @keyframes hop {
    0%,
    60%,
    100% {
      transform: none;
    }

    30% {
      transform: translateY(-14px);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    i {
      animation-name: blink;
    }

    @keyframes blink {
      30% {
        opacity: 0.4;
      }
    }
  }
</style>
