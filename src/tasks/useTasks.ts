import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { inTauri } from "../api";
import type { TaskProgressEvent, TaskSnapshot } from "./types";

export type TaskView = {
  latest: TaskProgressEvent;
  activity: string[];
  /** Displayed percent. It only moves toward the last real reported value. */
  shownPct: number;
  /** Wall-clock time of the last accepted event, used to pick the current task. */
  updatedAt: number;
};

/**
 * Subscribes to `task-progress`. Out-of-order events (seq <= last seen) are
 * dropped. The displayed percent eases toward the reported percent and never
 * exceeds it; it does not advance on its own when no event arrives.
 */
export function useTasks() {
  const [tasks, setTasks] = useState<Record<string, TaskView>>({});
  const seen = useRef<Record<string, number>>({});

  useEffect(() => {
    if (!inTauri()) return;
    let stop: (() => void) | undefined;
    invoke<TaskSnapshot[]>("list_tasks")
      .then((snaps) => {
        setTasks((prev) => {
          const next = { ...prev };
          for (const snap of snaps) {
            seen.current[snap.latest.taskId] = snap.latest.seq;
            next[snap.latest.taskId] = {
              latest: snap.latest,
              activity: snap.activity,
              shownPct: snap.latest.progressPct,
              updatedAt: Date.now(),
            };
          }
          return next;
        });
      })
      .catch(() => undefined);
    listen<TaskProgressEvent>("task-progress", (event) => {
      const payload = event.payload;
      const last = seen.current[payload.taskId] ?? 0;
      if (payload.seq <= last) return;
      seen.current[payload.taskId] = payload.seq;
      setTasks((prev) => {
        const prior = prev[payload.taskId];
        const activity = prior ? prior.activity.slice() : [];
        if (payload.liveMessage && activity[activity.length - 1] !== payload.liveMessage) {
          activity.push(payload.liveMessage);
          if (activity.length > 20) activity.shift();
        }
        return {
          ...prev,
          [payload.taskId]: {
            latest: payload,
            activity,
            shownPct: prior ? Math.min(prior.shownPct, payload.progressPct) : payload.progressPct,
            updatedAt: Date.now(),
          },
        };
      });
    }).then((fn) => {
      stop = fn;
    });
    return () => stop?.();
  }, []);

  // Ease the displayed value toward the real value only when at least one task
  // needs interpolation. When all progress bars have settled, no animation
  // frame loop runs so the UI stays idle and cool.
  const needsEase = Object.values(tasks).some(
    (view) => view.shownPct < view.latest.progressPct - 0.05,
  );
  useEffect(() => {
    if (!needsEase) return;
    let frame = 0;
    let last = performance.now();
    const tick = (now: number) => {
      const dt = Math.min(64, now - last);
      last = now;
      let stillNeeds = false;
      setTasks((prev) => {
        let changed = false;
        const next: Record<string, TaskView> = {};
        for (const [id, view] of Object.entries(prev)) {
          const target = view.latest.progressPct;
          if (view.shownPct >= target - 0.05) {
            next[id] = view.shownPct === target ? view : { ...view, shownPct: target };
            if (view.shownPct !== target) changed = true;
            continue;
          }
          const shown = Math.min(
            view.shownPct + (target - view.shownPct) * (1 - Math.exp(-dt / 120)),
            target,
          );
          if (shown < target - 0.05) stillNeeds = true;
          next[id] = { ...view, shownPct: shown };
          changed = true;
        }
        return changed ? next : prev;
      });
      if (stillNeeds) {
        frame = requestAnimationFrame(tick);
      }
    };
    frame = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(frame);
  }, [needsEase]);

  async function cancel(taskId: string) {
    if (!inTauri()) return;
    await invoke("cancel_task", { taskId });
  }

  return { tasks, cancel };
}
