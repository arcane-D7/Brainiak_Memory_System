import { lazy, Suspense, useState } from "react";
import { Button } from "../atoms/Button";
import { Bdg } from "../atoms/Bdg";
import { PageHead } from "../atoms/PageHead";
import { Pagination } from "../atoms/Pagination";
import { EmptyState } from "../atoms/EmptyState";
import { ConfirmDialog } from "../molecules/ConfirmDialog";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { Separator } from "@/components/ui/separator";
import { Skeleton } from "@/components/ui/skeleton";
import {
	Table,
	TableBody,
	TableCell,
	TableHead,
	TableHeader,
	TableRow,
} from "@/components/ui/table";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import {
	Tooltip,
	TooltipContent,
	TooltipProvider,
	TooltipTrigger,
} from "@/components/ui/tooltip";

/**
 * Dev-only primitive gallery (S93-010). Every shadcn-backed component in both
 * themes — the visual regression baseline for the S94/S95 migration waves.
 * Screenshots of this page are committed under audits/gallery-baseline/.
 */
function GalleryInner() {
	return (
		<TooltipProvider delayDuration={100}>
			<div className="mx-auto max-w-240 p-6">
				<PageHead prefix="dev.01" title="Primitive Gallery" />

				<section className="mb-6">
					<h2 className="mb-2 text-sm font-semibold text-[var(--t2)]">Button</h2>
					<div className="flex flex-wrap items-center gap-2">
						<Button>Primary</Button>
						<Button variant="ghost">Ghost</Button>
						<Button variant="danger">Danger</Button>
						<Button size="sm">Small</Button>
						<Button disabled>Disabled</Button>
					</div>
				</section>

				<section className="mb-6">
					<h2 className="mb-2 text-sm font-semibold text-[var(--t2)]">Badge (all tones)</h2>
					<div className="flex flex-wrap gap-2">
						<Bdg color="g">g</Bdg>
						<Bdg color="b">b</Bdg>
						<Bdg color="p">p</Bdg>
						<Bdg color="a">a</Bdg>
						<Bdg color="r">r</Bdg>
						<Bdg color="m">m</Bdg>
						<Bdg color="c">c</Bdg>
						<Bdg color="v">v</Bdg>
					</div>
				</section>

				<section className="mb-6">
					<h2 className="mb-2 text-sm font-semibold text-[var(--t2)]">Card</h2>
					<Card className="max-w-sm">
						<CardHeader>
							<CardTitle>Card title</CardTitle>
						</CardHeader>
						<CardContent>Card content on the Hermes surface token.</CardContent>
					</Card>
				</section>

				<section className="mb-6">
					<h2 className="mb-2 text-sm font-semibold text-[var(--t2)]">Input / Textarea</h2>
					<div className="flex max-w-md flex-col gap-2">
						<Input placeholder="Input placeholder…" />
						<Textarea placeholder="Textarea placeholder…" rows={2} />
					</div>
				</section>

				<section className="mb-6">
					<h2 className="mb-2 text-sm font-semibold text-[var(--t2)]">Tabs</h2>
					<Tabs defaultValue="a" className="max-w-md">
						<TabsList>
							<TabsTrigger value="a">Alpha</TabsTrigger>
							<TabsTrigger value="b">Beta</TabsTrigger>
						</TabsList>
						<TabsContent value="a">Alpha panel content.</TabsContent>
						<TabsContent value="b">Beta panel content.</TabsContent>
					</Tabs>
				</section>

				<section className="mb-6">
					<h2 className="mb-2 text-sm font-semibold text-[var(--t2)]">Table</h2>
					<Table className="max-w-md">
						<TableHeader>
							<TableRow>
								<TableHead>Key</TableHead>
								<TableHead>Value</TableHead>
							</TableRow>
						</TableHeader>
						<TableBody>
							<TableRow>
								<TableCell>alpha</TableCell>
								<TableCell>1</TableCell>
							</TableRow>
							<TableRow>
								<TableCell>beta</TableCell>
								<TableCell>2</TableCell>
							</TableRow>
						</TableBody>
					</Table>
				</section>

				<section className="mb-6">
					<h2 className="mb-2 text-sm font-semibold text-[var(--t2)]">Tooltip</h2>
					<Tooltip>
						<TooltipTrigger asChild>
							<Button variant="ghost">Hover me</Button>
						</TooltipTrigger>
						<TooltipContent>Tooltip content</TooltipContent>
					</Tooltip>
				</section>

				<section className="mb-6">
					<h2 className="mb-2 text-sm font-semibold text-[var(--t2)]">Separator / Skeleton / Pagination / EmptyState</h2>
					<Separator className="mb-3" />
					<div className="mb-3 flex gap-2">
						<Skeleton className="h-4 w-32" />
						<Skeleton className="h-4 w-20" />
					</div>
					<Pagination page={2} totalPages={5} onPageChange={() => {}} />
					<EmptyState
						icon="◇"
						title="Nothing here yet"
						hint="This is the shared empty state."
						actionLabel="Do something"
						onAction={() => {}}
					/>
				</section>

				<section className="mb-6">
					<h2 className="mb-2 text-sm font-semibold text-[var(--t2)]">ConfirmDialog (open by toggle)</h2>
					<ConfirmGalleryDemo />
				</section>
			</div>
		</TooltipProvider>
	);
}

function ConfirmGalleryDemo() {
	const [open, setOpen] = useState(false);
	return (
		<>
			<Button variant="danger" onClick={() => setOpen(true)}>
				Open confirm
			</Button>
			{open && (
				<ConfirmDialog
					title="Delete workspace?"
					message="This action cannot be undone. All workspace data will be removed."
					confirmLabel="Delete"
					variant="danger"
					onConfirm={() => setOpen(false)}
					onCancel={() => setOpen(false)}
				/>
			)}
		</>
	);
}

const Gallery = lazy(() => Promise.resolve({ default: GalleryInner }));

export default function DevGalleryPage() {
	return (
		<Suspense fallback={null}>
			<Gallery />
		</Suspense>
	);
}
