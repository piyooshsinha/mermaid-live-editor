<script lang="ts">
  /**
   * Entry point for co-editing.
   *
   * Hidden entirely when no backend answers, because a static deployment
   * cannot co-edit and a button that fails when pressed is worse than no
   * button. Everything it drives lives in `session.svelte.ts`; this is only
   * the surface.
   */
  import { collab, join, joinFromUrl, leave, sessionLink } from '$/collab/session.svelte';
  import { hasBackend } from '$/collab/server';
  import { buttonVariants } from '$/components/ui/button';
  import * as Dialog from '$/components/ui/dialog';
  import { Separator } from '$/components/ui/separator';
  import { TID } from '$/constants';
  import { onMount } from 'svelte';
  import { toast } from 'svelte-sonner';
  import GroupIcon from '~icons/material-symbols/groups';
  import CopyInput from '../CopyInput.svelte';

  let available = $state(false);
  let open = $state(false);
  let busy = $state(false);

  onMount(async () => {
    available = await hasBackend();
    if (!available) {
      return;
    }
    // A shared link should drop you into the session on open, not wait for the
    // button to be found and pressed.
    try {
      await joinFromUrl();
    } catch (error) {
      console.error('collab: could not rejoin room from URL', error);
      toast.error('Could not join that co-editing session.');
    }
  });

  const start = async () => {
    busy = true;
    try {
      await join();
    } catch (error) {
      console.error('collab: could not start session', error);
      toast.error('Could not start a co-editing session.');
    } finally {
      busy = false;
    }
  };

  const stop = () => {
    leave();
    open = false;
  };

  const label = $derived(
    collab.isLive ? `Live · ${collab.peers.length + 1}` : busy ? 'Starting…' : 'Co-edit'
  );
</script>

{#if available}
  <Dialog.Root bind:open>
    <Dialog.Trigger
      class={buttonVariants({ size: 'sm', variant: collab.isLive ? 'default' : 'outline' })}
      data-testid={TID.collabTrigger}
      title="Edit this diagram with other people">
      <span class="flex items-center gap-1.5">
        {#if collab.isLive}
          <!-- A live indicator earns its pulse; it is the one thing someone
               needs to confirm at a glance before they start typing. -->
          <span class="relative flex size-2">
            <span
              class="absolute inline-flex size-full animate-ping rounded-full bg-green-400 opacity-75"
            ></span>
            <span class="relative inline-flex size-2 rounded-full bg-green-500"></span>
          </span>
        {:else}
          <GroupIcon class="size-4" />
        {/if}
        {label}
      </span>
    </Dialog.Trigger>

    <Dialog.Content>
      <Dialog.Header>
        <Dialog.Title class="flex items-center gap-2 text-xl">
          <GroupIcon class="size-5" /> Co-edit
        </Dialog.Title>
        <Dialog.Description>
          Everyone with the link edits the same diagram, live.
        </Dialog.Description>
      </Dialog.Header>

      {#if collab.isLive}
        <div class="flex flex-col gap-4">
          <div class="flex flex-col gap-2">
            <h2 class="text-sm font-medium">Session link</h2>
            <CopyInput value={sessionLink()} />
            <Dialog.Description>
              Room <code class="font-mono">{collab.room}</code>
            </Dialog.Description>
          </div>

          <Separator />

          <div class="flex flex-col gap-2" data-testid={TID.collabPeers}>
            <h2 class="text-sm font-medium">
              In this session ({collab.peers.length + 1})
            </h2>
            <ul class="flex flex-col gap-1.5 text-sm">
              <li class="flex items-center gap-2">
                <span class="size-2.5 shrink-0 rounded-full bg-green-500"></span>
                <span>{collab.selfName}</span>
                <span class="text-muted-foreground text-xs">you</span>
              </li>
              {#each collab.peers as peer (peer.clientId)}
                <li class="flex items-center gap-2">
                  <span
                    class="size-2.5 shrink-0 rounded-full"
                    style="background-color: {peer.color}"></span>
                  <span>{peer.name}</span>
                </li>
              {:else}
                <li class="text-muted-foreground text-xs">
                  Nobody else yet — send them the link above.
                </li>
              {/each}
            </ul>
          </div>

          <Separator />

          <button class={buttonVariants({ size: 'sm', variant: 'outline' })} onclick={stop}>
            Leave session
          </button>
        </div>
      {:else}
        <div class="flex flex-col gap-4">
          <Dialog.Description>
            Starting a session publishes this diagram to the server so others can edit it with you.
            It stays on your own server, and leaving stops sharing.
          </Dialog.Description>
          <button class={buttonVariants({ size: 'sm' })} onclick={start} disabled={busy}>
            {busy ? 'Starting…' : 'Start a session'}
          </button>
          {#if collab.status === 'disconnected'}
            <Dialog.Description class="text-destructive">
              Lost the connection to the server — reconnecting.
            </Dialog.Description>
          {/if}
        </div>
      {/if}
    </Dialog.Content>
  </Dialog.Root>
{/if}
