import { FileWarning } from "lucide-react";
import { useEffect, useState } from "react";
import { t } from "../../lib/i18n";
import { asCmdError, type CmdError, commands, type OrphanTemp } from "../../lib/ipc";
import { Button, ErrorText } from "../../ui";

/** Temporary files left by an interrupted save (SAV-10): listed for the instance on screen,
 *  never deleted on their own; each goes only on an explicit click, and only while it is still the
 *  file that was listed. What an interrupted removal left has no token and may be a file of the
 *  person: it is only shown (ESC-02). A folder that could not be listed says why (ESC-03). */
export function OrphanNotice({ instanceId, version }: { instanceId: number; version: unknown }) {
  const [temps, setTemps] = useState<OrphanTemp[]>([]);
  const [refused, setRefused] = useState<CmdError | null>(null);
  const [failed, setFailed] = useState<CmdError | null>(null);
  // A refused removal lists again: what is on screen is no longer what is in the folder.
  const [round, setRound] = useState(0);
  useEffect(() => setFailed(null), [instanceId]);
  useEffect(() => {
    let alive = true;
    commands.orphanTemps(instanceId).then(
      (list) => {
        if (!alive) return;
        setTemps(list);
        setRefused(null);
      },
      (e: unknown) => {
        if (!alive) return;
        setTemps([]);
        setRefused(asCmdError(e));
      },
    );
    return () => {
      alive = false;
    };
  }, [instanceId, version, round]);
  const error = refused ?? failed;
  if (temps.length === 0 && !error) return null;
  const saves = temps.filter((x) => x.token !== null);
  const apart = temps.filter((x) => x.token === null);
  const remove = async ({ name, token }: OrphanTemp) => {
    if (token === null) return;
    try {
      await commands.removeOrphanTemp(instanceId, name, token);
      setTemps((all) => all.filter((x) => x.name !== name));
      setFailed(null);
    } catch (e) {
      setFailed(asCmdError(e));
      setRound((n) => n + 1);
    }
  };
  return (
    <div role="status" className="flex flex-none flex-col gap-1 border-b border-line bg-warn-bg px-6 py-2 text-[12.5px] text-warn">
      {saves.length > 0 ? <Heading>{t("conflict.orphans", { n: saves.length })}</Heading> : null}
      {saves.map((temp) => (
        <span key={temp.name} className="flex items-center gap-2 pl-6">
          <code className="min-w-0 flex-1 truncate font-code text-xs">{temp.name}</code>
          <Button onClick={() => void remove(temp)}>{t("conflict.removeOrphan", { name: temp.name })}</Button>
        </span>
      ))}
      {apart.length > 0 ? <Heading>{t("conflict.setApart", { n: apart.length })}</Heading> : null}
      {apart.map(({ name }) => (
        <code key={name} className="pl-6 font-code text-xs break-all">{name}</code>
      ))}
      {error ? <ErrorText error={error} /> : null}
    </div>
  );
}

function Heading({ children }: { children: string }) {
  return (
    <span className="flex items-center gap-2">
      <FileWarning aria-hidden="true" className="size-4 flex-none" />
      {children}
    </span>
  );
}
