import type { ReactNode } from "react";
import { Menu } from "@base-ui/react/menu";
import { Check } from "lucide-react";
import { Button } from "@/components/ui/button";

const item =
  "relative flex cursor-default items-center gap-2.5 rounded-md py-1.5 pr-3 pl-8 text-sm outline-none select-none data-highlighted:bg-accent data-highlighted:text-accent-foreground [&_svg]:size-3.5";

/** A button that opens a list with one choice in it. `children` go below the list. */
export function PlayerMenu<T extends string | number>({
  label,
  icon,
  options,
  value,
  onSelect,
  onOpenChange,
  children,
}: {
  label: string;
  icon: ReactNode;
  options: { value: T; label: string }[];
  value: T | undefined;
  onSelect: (value: T) => void;
  onOpenChange: (open: boolean) => void;
  children?: ReactNode;
}) {
  return (
    <Menu.Root onOpenChange={onOpenChange}>
      <Menu.Trigger render={<Button variant="ghost" size="icon-lg" aria-label={label} title={label} />}>{icon}</Menu.Trigger>
      <Menu.Portal>
        <Menu.Positioner side="top" align="end" sideOffset={12} className="dark z-50 outline-none">
          <Menu.Popup
            // Focus on the button would make the space bar open this again instead of pausing the film.
            finalFocus={(how) => how === "keyboard"}
            className="max-h-[60vh] min-w-44 max-w-96 overflow-y-auto rounded-lg border bg-popover p-1 text-popover-foreground shadow-xl outline-none dark:scheme-dark"
          >
            <Menu.RadioGroup value={value} onValueChange={onSelect}>
              <Menu.GroupLabel className="px-2.5 py-1.5 text-xs text-muted-foreground">{label}</Menu.GroupLabel>
              {options.map((option) => (
                <Menu.RadioItem key={option.value} value={option.value} closeOnClick className={item}>
                  <Menu.RadioItemIndicator className="absolute left-2.5">
                    <Check aria-hidden />
                  </Menu.RadioItemIndicator>
                  <span className="truncate">{option.label}</span>
                </Menu.RadioItem>
              ))}
            </Menu.RadioGroup>
            {children}
          </Menu.Popup>
        </Menu.Positioner>
      </Menu.Portal>
    </Menu.Root>
  );
}

export function PlayerMenuAction({ children, onClick }: { children: ReactNode; onClick: () => void }) {
  return (
    <>
      <Menu.Separator className="-mx-1 my-1 h-px bg-border" />
      <Menu.Item className={item} onClick={onClick}>
        {children}
      </Menu.Item>
    </>
  );
}
