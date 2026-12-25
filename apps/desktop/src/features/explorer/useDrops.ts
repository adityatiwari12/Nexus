import { useEffect } from "react";
import { toNexusError } from "../../ipc/client";
import { useApi, useOperationsStore, useTabsStore } from "../../state/context";
import { activeTab } from "../../state/tabs";

/** Lists scroll while files are held this close to their edge. */
const EDGE = 36;
const SCROLL_STEP = 12;

/**
 * Takes files that are dragged over the window, from Nexus or any other
 * program. Elements with `data-drop` name the folder they stand for.
 */
export function useDrops() {
  const api = useApi();
  const operations = useOperationsStore();
  const tabs = useTabsStore();
  useEffect(() => {
    let shown: Element | null = null;
    let folder: string | null = null;
    let scrolling = 0;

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
        void api.dragTarget(folder).catch(() => undefined);
      }
      return under;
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
      show(null);
      folder = null;
    }

    api
      .watchDrags((event) => {
        if (event.kind === "leave") {
          stop();
          return;
        }
        const x = event.x / devicePixelRatio;
        const y = event.y / devicePixelRatio;
        const under = pointAt(x, y);
        if (event.kind === "over") {
          scroll(under?.closest("[data-spot=files]") ?? null, x, y);
          return;
        }
        const target = folder;
        stop();
        if (target !== null) void operations.getState().drop(event.drag, target);
      })
      .catch((error: unknown) => {
        activeTab(tabs.getState()).explorer.getState().notify({ message: toNexusError(error).message });
      });
    return stop;
  }, [api, operations, tabs]);
}
