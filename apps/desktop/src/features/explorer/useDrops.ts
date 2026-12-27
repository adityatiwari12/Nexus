import { type RefObject, useEffect } from "react";
import { toNexusError } from "../../ipc/client";
import { useApi, useOperationsStore, useTabsStore } from "../../state/context";
import { useDrag } from "../../state/drag";
import { activeTab } from "../../state/tabs";
import { place as placeCard, type Point } from "./DragCard";

/** Lists scroll while files are held this close to their edge. */
const EDGE = 36;
const SCROLL_STEP = 12;
/** How long files are held over a tab before it opens. */
const OPEN_TAB = 500;
/** The folder that took the files stays marked this long. */
const TAKEN = 700;

/**
 * Takes files that are dragged over the window, from Nexus or any other
 * program. Elements with `data-drop` name the folder they stand for.
 */
export function useDrops(card: RefObject<HTMLDivElement | null>, at: RefObject<Point>) {
  const api = useApi();
  const operations = useOperationsStore();
  const tabs = useTabsStore();
  useEffect(() => {
    let shown: Element | null = null;
    let folder: string | null = null;
    let scrolling = 0;
    let tab: string | null = null;
    let opening = 0;
    let gone = false;

    function show(place: Element | null) {
      if (place === shown) return;
      shown?.removeAttribute("data-dropping");
      place?.setAttribute("data-dropping", "");
      shown = place;
    }

    function pointAt(x: number, y: number) {
      const under = document.elementFromPoint(x, y);
      // A question must be answered first.
      const place = document.querySelector("dialog[open]")
        ? null
        : (under?.closest("[data-drop]") ?? null);
      show(place);
      const target = place?.getAttribute("data-drop") ?? null;
      if (target !== folder) {
        folder = target;
        api.dragTarget(target).then(
          (effect) => {
            const { over, show: tell } = useDrag.getState();
            if (!gone && over && folder === target) tell({ ...over, effect, folder: target });
          },
          () => undefined,
        );
      }
      return under;
    }

    /** Opens a tab that files are held over. */
    function holdOver(under: Element | null) {
      const next = under?.closest("[data-tab]")?.getAttribute("data-tab") ?? null;
      if (next === tab) return;
      tab = next;
      window.clearTimeout(opening);
      if (next === null || document.querySelector("dialog[open]")) return;
      opening = window.setTimeout(() => {
        tabs.getState().activate(Number(next));
      }, OPEN_TAB);
    }

    function scroll(list: Element | null, x: number, y: number) {
      cancelAnimationFrame(scrolling);
      if (!list) return;
      const { top, bottom } = list.getBoundingClientRect();
      const step = y < top + EDGE ? -SCROLL_STEP : y > bottom - EDGE ? SCROLL_STEP : 0;
      if (step === 0) return;
      const before = list.scrollTop;
      scrolling = requestAnimationFrame(() => {
        list.scrollTop += step;
        if (list.scrollTop === before) return;
        pointAt(x, y);
        scroll(list, x, y);
      });
    }

    function stop() {
      cancelAnimationFrame(scrolling);
      window.clearTimeout(opening);
      tab = null;
      show(null);
      folder = null;
      useDrag.getState().show(null);
    }

    api
      .watchDrags((event) => {
        if (event.kind === "leave") {
          stop();
          return;
        }
        const x = event.x / devicePixelRatio;
        const y = event.y / devicePixelRatio;
        at.current = { x, y };
        const under = pointAt(x, y);
        if (event.kind === "over") {
          holdOver(under);
          const { over, show: tell } = useDrag.getState();
          const { count, effect } = event;
          // The answer about a new folder comes a moment later.
          const known = over?.folder === folder ? effect : (over?.effect ?? "none");
          const changed = over?.count !== count || over.effect !== known;
          if (changed) tell({ count, effect: known, folder: over?.folder ?? null });
          placeCard(card.current, at.current);
          scroll(under?.closest("[data-spot=files]") ?? null, x, y);
          return;
        }
        const target = folder;
        const taker = shown;
        stop();
        if (target !== null && taker) {
          taker.setAttribute("data-taken", "");
          window.setTimeout(() => {
            taker.removeAttribute("data-taken");
          }, TAKEN);
        }
        if (target !== null) void operations.getState().drop(event.drag, target);
      })
      .catch((error: unknown) => {
        activeTab(tabs.getState()).explorer.getState().notify({ message: toNexusError(error).message });
      });
    return () => {
      gone = true;
      stop();
    };
  }, [api, operations, tabs, card, at]);
}
